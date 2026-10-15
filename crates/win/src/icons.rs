//! Shell icons of files, programs and apps as PNG images for the user interface.
//!
//! `IShellItemImageFactory` delivers the icon Explorer shows, for paths as well as for
//! `shell:AppsFolder\…` entries of Store apps. It needs COM, so requests run on a dedicated
//! single-threaded apartment thread with a message loop. Results are cached in memory; icons of
//! ordinary documents are cached per file type because they do not differ between files.
//!
//! A shell extension or a drive that does not answer can hold that thread for a long time. The
//! queue is bounded, failures are remembered for a minute, and a thread that is stuck on one
//! call is replaced by a new one, so the other icons keep coming.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, TrySendError};
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};
use windows::core::HSTRING;

/// Smallest and largest edge length served.
pub const MIN_SIZE: u32 = 16;
pub const MAX_SIZE: u32 = 256;
/// Cached images; the cache is cleared when it is full (icons are cheap to recreate).
const CACHE_ENTRIES: usize = 1024;
const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// Requests waiting for the icon thread at most; more are refused at once.
const QUEUE: usize = 64;
/// A thread that works on one icon longer than this is considered stuck and replaced.
const STUCK_AFTER: Duration = Duration::from_secs(10);
/// Threads replaced at most within [`RESTART_WINDOW`] (each stuck one stays until its call
/// returns).
const MAX_RESTARTS: usize = 4;
const RESTART_WINDOW: Duration = Duration::from_secs(10 * 60);
/// How long a failed icon is not asked for again.
const FAILURE_TTL: Duration = Duration::from_secs(60);
/// How often the icon thread looks at its message queue while it waits for requests.
const PUMP_EVERY: Duration = Duration::from_millis(100);

/// File types whose files each have their own icon.
const OWN_ICON_TYPES: &[&str] = &["exe", "lnk", "ico", "url", "appref-ms", "cpl", "msc", "scr"];

type Png = Arc<Vec<u8>>;

/// An icon as the icon thread delivers it.
#[derive(Debug)]
struct Rendered {
    png: Png,
    /// The target is a folder (its icon belongs to it alone, whatever its name ends with).
    folder: bool,
}

type Job = (String, u32, mpsc::Sender<Result<Rendered, String>>);

/// One icon thread.
#[derive(Debug)]
struct Worker {
    jobs: mpsc::SyncSender<Job>,
    /// When the call the thread is working on started; `None` while it waits.
    busy_since: Arc<Mutex<Option<Instant>>>,
}

/// Renders and caches icons.
#[derive(Debug)]
pub struct IconService {
    worker: Mutex<Worker>,
    /// When threads were replaced lately.
    restarts: Mutex<Vec<Instant>>,
    cache: Mutex<HashMap<(String, u32), Png>>,
    failures: Mutex<HashMap<(String, u32), Instant>>,
}

/// Cache key: the file type for ordinary documents, otherwise the target itself. Decided by the
/// name alone; looking at the disk could block the caller (folders are told apart by the icon
/// thread).
pub fn cache_key(target: &str) -> String {
    let lower = target.to_lowercase();
    if lower.starts_with("shell:") {
        return lower;
    }
    match Path::new(target)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
    {
        Some(ext) if !OWN_ICON_TYPES.contains(&ext.as_str()) => format!("*.{ext}"),
        _ => lower,
    }
}

fn spawn_worker() -> Result<Worker, String> {
    let (tx, rx) = mpsc::sync_channel::<Job>(QUEUE);
    let busy_since = Arc::new(Mutex::new(None));
    let busy = busy_since.clone();
    thread::Builder::new()
        .name("scry-icons".to_owned())
        .spawn(move || {
            // SAFETY: called once at the start of this thread, before any COM use on it.
            let init =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            if init.is_err() {
                tracing::warn!(code = ?init, "CoInitializeEx failed on the icon thread");
            }
            loop {
                match rx.recv_timeout(PUMP_EVERY) {
                    Ok((target, size, reply)) => {
                        *busy.lock() = Some(Instant::now());
                        let result = render(&target, size);
                        *busy.lock() = None;
                        let _ = reply.send(result);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                pump_messages();
            }
        })
        .map_err(|e| format!("cannot start the icon thread: {e}"))?;
    Ok(Worker {
        jobs: tx,
        busy_since,
    })
}

/// Handles the messages of this thread (COM objects of a single-threaded apartment and shell
/// extensions rely on them).
fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: the standard message loop on this thread's own queue; `msg` is a valid MSG.
    unsafe {
        while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }
}

impl IconService {
    pub fn start() -> Result<Self, String> {
        Ok(Self {
            worker: Mutex::new(spawn_worker()?),
            restarts: Mutex::new(Vec::new()),
            cache: Mutex::new(HashMap::new()),
            failures: Mutex::new(HashMap::new()),
        })
    }

    /// The icon of `target` (a path or `shell:` name) as PNG with `size` pixels per edge.
    pub fn png(&self, target: &str, size: u32) -> Result<Png, String> {
        let size = size.clamp(MIN_SIZE, MAX_SIZE);
        let own = (target.to_lowercase(), size);
        let shared = (cache_key(target), size);
        {
            let cache = self.cache.lock();
            if let Some(hit) = cache.get(&own).or_else(|| cache.get(&shared)) {
                return Ok(hit.clone());
            }
        }
        if self
            .failures
            .lock()
            .get(&own)
            .is_some_and(|at| at.elapsed() < FAILURE_TTL)
        {
            return Err("no icon (failed a moment ago)".to_owned());
        }
        let (tx, rx) = mpsc::channel();
        self.send((target.to_owned(), size, tx))?;
        let result = rx
            .recv_timeout(CALL_TIMEOUT)
            .unwrap_or_else(|_| Err("no icon in time".to_owned()));
        match result {
            Ok(r) => {
                let mut cache = self.cache.lock();
                if cache.len() >= CACHE_ENTRIES {
                    cache.clear();
                }
                cache.insert(if r.folder { own } else { shared }, r.png.clone());
                Ok(r.png)
            }
            Err(e) => {
                let mut failures = self.failures.lock();
                if failures.len() >= CACHE_ENTRIES {
                    failures.clear();
                }
                failures.insert(own, Instant::now());
                Err(e)
            }
        }
    }

    /// Hands a request to the icon thread, replacing the thread when it is stuck or gone.
    fn send(&self, job: Job) -> Result<(), String> {
        let mut worker = self.worker.lock();
        let stuck = worker
            .busy_since
            .lock()
            .is_some_and(|at| at.elapsed() > STUCK_AFTER);
        if stuck {
            self.restart(&mut worker)?;
        }
        match worker.jobs.try_send(job) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err("too many icon requests at once".to_owned()),
            Err(TrySendError::Disconnected(job)) => {
                self.restart(&mut worker)?;
                worker
                    .jobs
                    .try_send(job)
                    .map_err(|_| "the icon thread has stopped".to_owned())
            }
        }
    }

    fn restart(&self, worker: &mut Worker) -> Result<(), String> {
        {
            let mut restarts = self.restarts.lock();
            restarts.retain(|at| at.elapsed() < RESTART_WINDOW);
            if restarts.len() >= MAX_RESTARTS {
                return Err("the icon thread does not answer".to_owned());
            }
            restarts.push(Instant::now());
        }
        tracing::warn!("the icon thread is stuck; a new one takes over");
        // The old thread ends when its call returns and it finds its queue closed.
        *worker = spawn_worker()?;
        Ok(())
    }
}

/// DRIVE_REMOTE of `GetDriveTypeW`.
const DRIVE_REMOTE: u32 = 4;

/// Whether a drive letter is mapped to a network share (`GetDriveTypeW`; answers without
/// touching the network, also for a disconnected share).
pub fn is_network_drive(letter: char) -> bool {
    if !letter.is_ascii_alphabetic() {
        return false;
    }
    let root = HSTRING::from(format!("{letter}:\\"));
    // SAFETY: plain query with a valid, NUL-terminated root path.
    unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(&root) == DRIVE_REMOTE }
}

/// Whether `path` is on a network share: a UNC path or a mapped network drive. Reading such a
/// path can block for many seconds when the server is away.
pub fn is_network_path(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with(r"\\") || (b.len() >= 2 && b[1] == b':' && is_network_drive(char::from(b[0])))
}

/// Deletes a GDI bitmap when dropped.
struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        // SAFETY: the bitmap was returned by GetImage and is owned by us.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

fn render(target: &str, size: u32) -> Result<Rendered, String> {
    let png = render_png(target, size)?;
    // On this thread, which may block: whether a path ending in ".pdf" is a folder after all.
    let folder = !target.to_lowercase().starts_with("shell:") && Path::new(target).is_dir();
    Ok(Rendered {
        png: Arc::new(png),
        folder,
    })
}

fn render_png(target: &str, size: u32) -> Result<Vec<u8>, String> {
    let name = HSTRING::from(target);
    // SAFETY: `name` is a valid string for the call; the returned interface is reference counted.
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(&name, None) }
        .map_err(|e| format!("no shell item: {}", e.message()))?;
    let edge = i32::try_from(size).map_err(|_| "size out of range".to_owned())?;
    // SAFETY: plain COM call; the bitmap is owned by the caller and deleted by OwnedBitmap.
    let bitmap = unsafe {
        factory.GetImage(
            SIZE { cx: edge, cy: edge },
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
        )
    }
    .map_err(|e| format!("no icon: {}", e.message()))?;
    let bitmap = OwnedBitmap(bitmap);
    let (width, height, bgra) = read_bits(bitmap.0)?;
    let rgba = to_rgba(&bgra);
    encode_png(width, height, &rgba)
}

/// Reads a bitmap as top-down 32-bit BGRA.
fn read_bits(bitmap: HBITMAP) -> Result<(u32, u32, Vec<u8>), String> {
    let mut info = BITMAP::default();
    // SAFETY: `info` is a BITMAP-sized writable buffer.
    let n = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            i32::try_from(std::mem::size_of::<BITMAP>()).unwrap_or(0),
            Some((&raw mut info).cast::<c_void>()),
        )
    };
    if n == 0 || info.bmWidth <= 0 || info.bmHeight == 0 {
        return Err("unreadable bitmap".to_owned());
    }
    let width = info.bmWidth;
    let height = info.bmHeight.abs();
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).unwrap_or(0),
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let w = u32::try_from(width).map_err(|_| "bad width".to_owned())?;
    let h = u32::try_from(height).map_err(|_| "bad height".to_owned())?;
    let mut bits = vec![0u8; (w as usize) * (h as usize) * 4];
    // SAFETY: a memory DC compatible with the screen; deleted below.
    let dc = unsafe { CreateCompatibleDC(None) };
    // SAFETY: `bits` holds `h` rows of `w` 32-bit pixels as described by `header`.
    let lines = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            h,
            Some(bits.as_mut_ptr().cast::<c_void>()),
            &raw mut header,
            DIB_RGB_COLORS,
        )
    };
    // SAFETY: the DC was created above.
    let _ = unsafe { DeleteDC(dc) };
    if lines == 0 {
        return Err("cannot read the bitmap".to_owned());
    }
    Ok((w, h, bits))
}

/// Premultiplied BGRA (what the shell delivers) to straight RGBA. Bitmaps without any alpha are
/// treated as opaque.
pub fn to_rgba(bgra: &[u8]) -> Vec<u8> {
    let pixels = bgra.as_chunks::<4>().0;
    let has_alpha = pixels.iter().any(|p| p[3] != 0);
    let mut out = Vec::with_capacity(bgra.len());
    for p in pixels {
        let (b, g, r, a) = (p[0], p[1], p[2], if has_alpha { p[3] } else { 255 });
        let unmultiply = |c: u8| -> u8 {
            if a == 0 || a == 255 {
                c
            } else {
                u8::try_from((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).unwrap_or(255)
            }
        };
        out.extend_from_slice(&[unmultiply(r), unmultiply(g), unmultiply(b), a]);
    }
    out
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shell answers icon requests from several threads at once with "invalid parameter"
    /// now and then; the tests that ask it run one after the other.
    fn one_at_a_time() -> parking_lot::MutexGuard<'static, ()> {
        static SHELL: Mutex<()> = Mutex::new(());
        SHELL.lock()
    }

    #[test]
    fn local_drives_are_no_network_drives() {
        let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
        let letter = system.chars().next().unwrap();
        assert!(!is_network_drive(letter));
        assert!(!is_network_drive('1'));
    }

    #[test]
    fn cache_keys() {
        assert_eq!(cache_key(r"C:\Docs\Report.PDF"), "*.pdf");
        assert_eq!(cache_key(r"C:\Tools\app.exe"), r"c:\tools\app.exe");
        assert_eq!(
            cache_key(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            r"shell:appsfolder\microsoft.windowscalculator_8wekyb3d8bbwe!app"
        );
        assert_eq!(cache_key(r"C:\Windows"), r"c:\windows");
        // Decided by the name: a folder called "x.pdf" is told apart by the icon thread.
        assert_eq!(cache_key(r"C:\Docs\Archive.2024"), "*.2024");
        assert!(is_network_path(r"\\server\share\x.txt"));
        assert!(!is_network_path(r"C:\Windows\win.ini"));
    }

    #[test]
    fn folders_keep_their_own_icon_and_failures_are_remembered() {
        let _serial = one_at_a_time();
        let service = IconService::start().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Archive.pdf");
        std::fs::create_dir(&folder).unwrap();
        let folder = folder.display().to_string();
        let png = service.png(&folder, 32).unwrap();
        let cache = service.cache.lock();
        assert!(cache.contains_key(&(folder.to_lowercase(), 32)));
        assert!(
            !cache.contains_key(&("*.pdf".to_owned(), 32)),
            "not the icon of all PDFs"
        );
        drop(cache);
        assert!(Arc::ptr_eq(&png, &service.png(&folder, 32).unwrap()));
        // A failure is not tried again right away.
        assert!(service.png(r"C:\does\not\exist\x.exe", 32).is_err());
        let err = service.png(r"C:\does\not\exist\x.exe", 32).unwrap_err();
        assert!(err.contains("a moment ago"), "{err}");
    }

    #[test]
    fn a_stuck_thread_is_replaced() {
        let _serial = one_at_a_time();
        let service = IconService::start().unwrap();
        *service.worker.lock().busy_since.lock() =
            Some(Instant::now().checked_sub(STUCK_AFTER * 2).unwrap());
        let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned());
        service.png(&format!(r"{windir}\explorer.exe"), 32).unwrap();
        assert_eq!(service.restarts.lock().len(), 1);
    }

    #[test]
    fn unpremultiplies_and_treats_missing_alpha_as_opaque() {
        // Half-transparent white (premultiplied 128,128,128,128) and a transparent pixel.
        assert_eq!(
            to_rgba(&[128, 128, 128, 128, 0, 0, 0, 0]),
            [255, 255, 255, 128, 0, 0, 0, 0]
        );
        // No alpha anywhere: an old-style icon.
        assert_eq!(to_rgba(&[1, 2, 3, 0]), [3, 2, 1, 255]);
    }

    #[test]
    fn renders_a_real_icon() {
        let _serial = one_at_a_time();
        let service = IconService::start().unwrap();
        let windir = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned());
        let png = service.png(&format!(r"{windir}\explorer.exe"), 32).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        // The second call comes from the cache.
        let again = service.png(&format!(r"{windir}\explorer.exe"), 32).unwrap();
        assert!(Arc::ptr_eq(&png, &again));
        assert!(service.png(r"C:\does\not\exist\x.exe", 32).is_err());
    }
}
