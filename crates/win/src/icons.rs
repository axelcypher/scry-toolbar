//! Shell icons of files, programs and apps as PNG images for the user interface.
//!
//! `IShellItemImageFactory` delivers the icon Explorer shows, for paths as well as for
//! `shell:AppsFolder\…` entries of Store apps. It needs COM, so requests run on one dedicated
//! single-threaded apartment thread. Results are cached in memory; icons of ordinary documents
//! are cached per file type because they do not differ between files.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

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
use windows::core::HSTRING;

/// Smallest and largest edge length served.
pub const MIN_SIZE: u32 = 16;
pub const MAX_SIZE: u32 = 256;
/// Cached images; the cache is cleared when it is full (icons are cheap to recreate).
const CACHE_ENTRIES: usize = 1024;
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// File types whose files each have their own icon.
const OWN_ICON_TYPES: &[&str] = &["exe", "lnk", "ico", "url", "appref-ms", "cpl", "msc", "scr"];

type Png = Arc<Vec<u8>>;
type Job = (String, u32, mpsc::Sender<Result<Png, String>>);

/// Renders and caches icons.
#[derive(Debug)]
pub struct IconService {
    jobs: mpsc::Sender<Job>,
    cache: Mutex<HashMap<(String, u32), Png>>,
}

/// Cache key: the file type for ordinary documents, otherwise the target itself.
pub fn cache_key(target: &str) -> String {
    let lower = target.to_lowercase();
    if lower.starts_with("shell:") {
        return lower;
    }
    let path = Path::new(target);
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
    {
        Some(ext) if !OWN_ICON_TYPES.contains(&ext.as_str()) && !path.is_dir() => {
            format!("*.{ext}")
        }
        _ => lower,
    }
}

impl IconService {
    pub fn start() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("scry-icons".to_owned())
            .spawn(move || {
                // SAFETY: called once at the start of this thread, before any COM use on it.
                let init = unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
                };
                if init.is_err() {
                    tracing::warn!(code = ?init, "CoInitializeEx failed on the icon thread");
                }
                while let Ok((target, size, reply)) = rx.recv() {
                    let _ = reply.send(render(&target, size).map(Arc::new));
                }
            })
            .map_err(|e| format!("cannot start the icon thread: {e}"))?;
        Ok(Self {
            jobs: tx,
            cache: Mutex::new(HashMap::new()),
        })
    }

    /// The icon of `target` (a path or `shell:` name) as PNG with `size` pixels per edge.
    pub fn png(&self, target: &str, size: u32) -> Result<Png, String> {
        let size = size.clamp(MIN_SIZE, MAX_SIZE);
        let key = (cache_key(target), size);
        if let Some(hit) = self.cache.lock().get(&key) {
            return Ok(hit.clone());
        }
        let (tx, rx) = mpsc::channel();
        self.jobs
            .send((target.to_owned(), size, tx))
            .map_err(|_| "the icon thread has stopped".to_owned())?;
        let png = rx
            .recv_timeout(CALL_TIMEOUT)
            .unwrap_or_else(|_| Err("no icon in time".to_owned()))?;
        let mut cache = self.cache.lock();
        if cache.len() >= CACHE_ENTRIES {
            cache.clear();
        }
        cache.insert(key, png.clone());
        Ok(png)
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

/// Deletes a GDI bitmap when dropped.
struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        // SAFETY: the bitmap was returned by GetImage and is owned by us.
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

fn render(target: &str, size: u32) -> Result<Vec<u8>, String> {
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
