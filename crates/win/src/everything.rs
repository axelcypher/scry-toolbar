//! Everything (voidtools) file search over its window-message IPC (version 1.4).
//!
//! A query is sent to Everything's hidden window with `WM_COPYDATA` (`EVERYTHING_IPC_QUERY2`);
//! Everything answers with another `WM_COPYDATA` to a reply window. Scry owns one message-only
//! window on a dedicated thread for that; queries are passed to the thread and answered through a
//! channel. The reply comes from another process and is parsed with full bounds checking.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, HWND_MESSAGE, MSG,
    MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, RegisterClassExW, SMTO_NORMAL,
    SendMessageTimeoutW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSEXW,
};
use windows::core::{HSTRING, w};

/// Window class of Everything's IPC window; a named instance (`-instance <name>`) appends
/// `_(<name>)`. Everything 1.5 runs as the instance "1.5a" unless told otherwise.
const EVERYTHING_CLASS: &str = "EVERYTHING_TASKBAR_NOTIFICATION";
const EVERYTHING_15_INSTANCE: &str = "1.5a";

/// The instance configured in `files.instance` (`None`: the default instance).
static INSTANCE: parking_lot::RwLock<Option<String>> = parking_lot::RwLock::new(None);

/// Sets the Everything instance to talk to (`files.instance`); empty means the default one.
pub fn set_instance(name: Option<&str>) {
    *INSTANCE.write() = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned);
}

/// The window classes to look for, in order: the configured instance, the default one,
/// Everything 1.5's.
fn window_classes() -> Vec<String> {
    let mut out = Vec::with_capacity(3);
    if let Some(name) = INSTANCE.read().as_deref() {
        out.push(format!("{EVERYTHING_CLASS}_({name})"));
    }
    out.push(EVERYTHING_CLASS.to_owned());
    out.push(format!("{EVERYTHING_CLASS}_({EVERYTHING_15_INSTANCE})"));
    out
}

/// Everything's IPC window, if one of the known instances runs.
fn find_window() -> Option<HWND> {
    window_classes().into_iter().find_map(|class| {
        let class = HSTRING::from(class);
        // SAFETY: plain window lookup by a NUL-terminated class name.
        unsafe { FindWindowW(&class, None) }
            .ok()
            .filter(|h| !h.is_invalid())
    })
}
const COPYDATA_QUERY2W: usize = 18;
/// `dwData` of the replies (Everything echoes the value of the query): this tag in the upper
/// half, a number per query in the lower half, so a late answer to an earlier query is never
/// taken for the current one.
const REPLY_TAG: u32 = 0x5C27_0000;
const REPLY_MASK: u32 = 0xFFFF_0000;

const REQUEST_FULL_PATH: u32 = 0x0000_0004;
const REQUEST_SIZE: u32 = 0x0000_0010;
const REQUEST_DATE_MODIFIED: u32 = 0x0000_0040;
const ITEM_FOLDER: u32 = 0x0000_0001;
/// `EVERYTHING_SORT_DATE_MODIFIED_DESCENDING`.
const SORT_DATE_MODIFIED_DESC: u32 = 14;

/// One file or folder found by Everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub folder: bool,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

/// Why a query failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EverythingError {
    #[error("Everything is not running")]
    NotRunning,
    #[error("Everything did not answer in time")]
    Timeout,
    #[error("Everything sent an answer that could not be read")]
    BadReply,
    #[error("the Everything connection is not available: {0}")]
    Unavailable(String),
}

/// Builds the `EVERYTHING_IPC_QUERY2` buffer; `reply_id` comes back as `dwData` of the answer.
fn query_buffer(reply_hwnd: u32, reply_id: u32, search: &str, max_results: u32) -> Vec<u8> {
    let mut buf = Vec::with_capacity(28 + search.len() * 2 + 2);
    for v in [
        reply_hwnd,
        reply_id,
        0,
        0,
        max_results,
        REQUEST_FULL_PATH | REQUEST_SIZE | REQUEST_DATE_MODIFIED,
        SORT_DATE_MODIFIED_DESC,
    ] {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    for unit in search.encode_utf16().chain(std::iter::once(0)) {
        buf.extend_from_slice(&unit.to_le_bytes());
    }
    buf
}

fn read_u32(buf: &[u8], at: usize) -> Option<u32> {
    let bytes = buf.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(buf: &[u8], at: usize) -> Option<u64> {
    let bytes = buf.get(at..at.checked_add(8)?)?;
    let mut a = [0u8; 8];
    a.copy_from_slice(bytes);
    Some(u64::from_le_bytes(a))
}

/// Converts a FILETIME (100 ns since 1601) to `SystemTime`.
fn filetime(ft: u64) -> Option<SystemTime> {
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    if ft == 0 || ft == u64::MAX {
        return None;
    }
    let since_unix = ft.checked_sub(EPOCH_DIFF_100NS)?;
    UNIX_EPOCH.checked_add(Duration::from_nanos(since_unix.saturating_mul(100)))
}

/// Parses an `EVERYTHING_IPC_LIST2` reply. Every offset is checked against the buffer.
pub fn parse_reply(buf: &[u8]) -> Result<Vec<Found>, EverythingError> {
    let bad = || EverythingError::BadReply;
    let num = read_u32(buf, 4).ok_or_else(bad)? as usize;
    let flags = read_u32(buf, 12).ok_or_else(bad)?;
    let header = 20usize;
    if num > 100_000 || header + num * 8 > buf.len() {
        return Err(bad());
    }
    let mut out = Vec::with_capacity(num);
    for i in 0..num {
        let item_flags = read_u32(buf, header + i * 8).ok_or_else(bad)?;
        let mut at = read_u32(buf, header + i * 8 + 4).ok_or_else(bad)? as usize;
        let mut path = None;
        let mut size = None;
        let mut modified = None;
        if flags & REQUEST_FULL_PATH != 0 {
            let len = read_u32(buf, at).ok_or_else(bad)? as usize;
            let start = at + 4;
            let end = start
                .checked_add(len.checked_mul(2).ok_or_else(bad)?)
                .ok_or_else(bad)?;
            let bytes = buf.get(start..end).ok_or_else(bad)?;
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            path = Some(PathBuf::from(String::from_utf16_lossy(&units)));
            at = end + 2; // terminating NUL
        }
        if flags & REQUEST_SIZE != 0 {
            let v = read_u64(buf, at).ok_or_else(bad)?;
            size = (v != u64::MAX).then_some(v);
            at += 8;
        }
        if flags & REQUEST_DATE_MODIFIED != 0 {
            modified = filetime(read_u64(buf, at).ok_or_else(bad)?);
        }
        if let Some(path) = path {
            out.push(Found {
                path,
                folder: item_flags & ITEM_FOLDER != 0,
                size,
                modified,
            });
        }
    }
    Ok(out)
}

/// Whether Everything's IPC window exists.
pub fn is_running() -> bool {
    find_window().is_some()
}

/// A query: search, maximum, time limit, when it was asked, where the answer goes.
/// A query for the reply thread: search, most results, the deadline of the query (when its
/// caller stops waiting) and where the answer goes.
type Job = (
    String,
    u32,
    Instant,
    mpsc::Sender<Result<Vec<Found>, EverythingError>>,
);

/// How much longer than its time limit a caller waits for the reply thread to hand over the
/// result (the thread itself stops at the query's deadline).
const HANDOVER: Duration = Duration::from_millis(500);

/// Client for Everything's IPC; create one and share it (each owns a reply thread).
#[derive(Debug)]
pub struct Everything {
    jobs: mpsc::Sender<Job>,
}

/// What the reply window waits for: the id of the current query and the window that may send
/// its answer (Everything's).
#[derive(Debug, Clone, Copy, Default)]
struct Expected {
    id: u32,
    sender: isize,
}

thread_local! {
    static REPLY: std::cell::RefCell<Option<Vec<u8>>> = const { std::cell::RefCell::new(None) };
    static EXPECTED: std::cell::Cell<Expected> = const { std::cell::Cell::new(Expected { id: 0, sender: 0 }) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA && lparam.0 != 0 {
        // SAFETY: for WM_COPYDATA, lparam points to a COPYDATASTRUCT valid during this call.
        let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        #[allow(clippy::cast_possible_truncation)]
        let id = cds.dwData as u32;
        if id & REPLY_MASK == REPLY_TAG {
            let expected = EXPECTED.with(std::cell::Cell::get);
            // `wParam` names the sending window; 0 means it did not say (accepted: whether every
            // Everything version names itself is not known).
            let sender_ok = wparam.0 == 0 || wparam.0 as isize == expected.sender;
            if id == expected.id && sender_ok && !cds.lpData.is_null() {
                // SAFETY: lpData points to cbData readable bytes for the duration of the message.
                let data = unsafe {
                    std::slice::from_raw_parts(cds.lpData.cast::<u8>(), cds.cbData as usize)
                }
                .to_vec();
                REPLY.with(|r| *r.borrow_mut() = Some(data));
            } else {
                tracing::debug!(
                    id,
                    expected = expected.id,
                    sender_ok,
                    "Everything: an answer that is not for the current query was dropped"
                );
            }
            // A late answer to an earlier query (or a foreign one) is taken and dropped.
            return LRESULT(1);
        }
    }
    // SAFETY: default processing of other messages.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

impl Everything {
    /// Starts the reply thread.
    pub fn start() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        thread::Builder::new()
            .name("scry-everything".to_owned())
            .spawn(move || {
                let hwnd = match create_reply_window() {
                    Ok(h) => {
                        let _ = ready_tx.send(Ok(()));
                        h
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                // Reply ids are hard to guess from the outside: a 16-bit hash of a counter with a key
                // chosen at random per process.
                let key = std::collections::hash_map::RandomState::new();
                let (mut counter, mut last) = (0u64, 0u32);
                while let Ok((search, max, deadline, reply)) = rx.recv() {
                    // A query whose time is up (Everything was slow with the one before) is not
                    // run: queued, it would only make the following queries late as well.
                    if Instant::now() >= deadline {
                        let _ = reply.send(Err(EverythingError::Timeout));
                        continue;
                    }
                    counter += 1;
                    #[allow(clippy::cast_possible_truncation)]
                    let mut low =
                        (std::hash::BuildHasher::hash_one(&key, counter) as u32 & 0xFFFF).max(1);
                    if low == last {
                        low = low % 0xFFFF + 1;
                    }
                    last = low;
                    let _ = reply.send(run_query(hwnd, REPLY_TAG | low, &search, max, deadline));
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "the Everything thread did not start".to_owned())??;
        Ok(Self { jobs: tx })
    }

    /// Runs a query in Everything's search syntax. `timeout` is the whole time the query may
    /// take, from now: waiting behind an earlier query, sending it to Everything and waiting
    /// for the answer share one deadline.
    pub fn query(
        &self,
        search: &str,
        max_results: u32,
        timeout: Duration,
    ) -> Result<Vec<Found>, EverythingError> {
        // A query never waits longer than a minute (and `Instant + Duration::MAX` would panic).
        let timeout = timeout.min(Duration::from_secs(60));
        let (tx, rx) = mpsc::channel();
        let deadline = Instant::now() + timeout;
        self.jobs
            .send((search.to_owned(), max_results, deadline, tx))
            .map_err(|_| EverythingError::Unavailable("thread stopped".to_owned()))?;
        rx.recv_timeout(timeout + HANDOVER)
            .unwrap_or(Err(EverythingError::Timeout))
    }
}

fn create_reply_window() -> Result<HWND, String> {
    // SAFETY: registering a window class with a static wndproc and creating a message-only
    // window owned by this thread.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| e.message())?;
        let class = w!("ScryEverythingReply");
        let wc = WNDCLASSEXW {
            cbSize: u32::try_from(std::mem::size_of::<WNDCLASSEXW>()).unwrap_or(0),
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Registering twice (second client) fails harmlessly; creation below still works.
        let _ = RegisterClassExW(&raw const wc);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Scry"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.message())
    }
}

/// Sends one query and waits for its answer, both until `deadline`.
fn run_query(
    reply: HWND,
    id: u32,
    search: &str,
    max: u32,
    deadline: Instant,
) -> Result<Vec<Found>, EverythingError> {
    let target = find_window().ok_or(EverythingError::NotRunning)?;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let reply_hwnd = reply.0 as usize as u32;
    let buf = query_buffer(reply_hwnd, id, search, max);
    let cds = COPYDATASTRUCT {
        dwData: COPYDATA_QUERY2W,
        cbData: u32::try_from(buf.len()).map_err(|_| EverythingError::BadReply)?,
        lpData: buf.as_ptr().cast_mut().cast::<c_void>(),
    };
    REPLY.with(|r| *r.borrow_mut() = None);
    EXPECTED.with(|e| {
        e.set(Expected {
            id,
            sender: target.0 as isize,
        });
    });
    let mut result = 0usize;
    // The send may take what is left of the query's time, no more (at least 1 ms: 0 would not
    // wait at all).
    let left = deadline.saturating_duration_since(Instant::now());
    let timeout_ms = u32::try_from(left.as_millis()).unwrap_or(u32::MAX).max(1);
    // SAFETY: `cds` and `buf` stay alive for the synchronous call; Everything copies the data.
    let sent = unsafe {
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(reply.0 as usize),
            LPARAM((&raw const cds) as isize),
            // SMTO_NORMAL keeps handling sent messages, in case Everything answers before returning.
            // No SMTO_ABORTIFHUNG: while Everything works through many file changes (a build)
            // Windows takes it for hung and the call would fail at once, although Everything
            // answers within the time limit.
            SMTO_NORMAL,
            timeout_ms,
            Some(&raw mut result),
        )
    };
    if sent.0 == 0 || result == 0 {
        return Err(EverythingError::Timeout);
    }
    // Pump messages until the reply arrives, within the same deadline: the send does not start
    // a second wait.
    loop {
        if let Some(data) = REPLY.with(|r| r.borrow_mut().take()) {
            return parse_reply(&data);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(EverythingError::Timeout);
        }
        // SAFETY: waits for input on this thread's queue, then dispatches pending messages
        // (sent WM_COPYDATA is delivered inside PeekMessage).
        unsafe {
            let _ = MsgWaitForMultipleObjects(
                None,
                false,
                u32::try_from(left.as_millis()).unwrap_or(u32::MAX),
                QS_ALLINPUT,
            );
            let mut msg = MSG::default();
            while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a reply like Everything does.
    fn reply(items: &[(&str, bool, u64, u64)]) -> Vec<u8> {
        let flags = REQUEST_FULL_PATH | REQUEST_SIZE | REQUEST_DATE_MODIFIED;
        let header = 20 + items.len() * 8;
        let mut data = Vec::new();
        let mut table = Vec::new();
        for (path, folder, size, ft) in items {
            let offset = header + data.len();
            table.extend_from_slice(&u32::from(*folder).to_le_bytes());
            table.extend_from_slice(&u32::try_from(offset).unwrap().to_le_bytes());
            let units: Vec<u16> = path.encode_utf16().collect();
            data.extend_from_slice(&u32::try_from(units.len()).unwrap().to_le_bytes());
            for u in units.iter().chain(std::iter::once(&0)) {
                data.extend_from_slice(&u.to_le_bytes());
            }
            data.extend_from_slice(&size.to_le_bytes());
            data.extend_from_slice(&ft.to_le_bytes());
        }
        let mut out = Vec::new();
        for v in [
            items.len() as u32,
            items.len() as u32,
            0,
            flags,
            SORT_DATE_MODIFIED_DESC,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend(table);
        out.extend(data);
        out
    }

    #[test]
    fn parses_replies() {
        // 2024-01-01T00:00:00Z as FILETIME.
        let ft = 133_485_408_000_000_000u64;
        let buf = reply(&[
            (r"C:\Users\me\report.pdf", false, 1234, ft),
            (r"C:\Projekte\ä", true, u64::MAX, 0),
        ]);
        let found = parse_reply(&buf).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].path, PathBuf::from(r"C:\Users\me\report.pdf"));
        assert_eq!(found[0].size, Some(1234));
        assert_eq!(
            found[0]
                .modified
                .unwrap()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            1_704_067_200
        );
        assert!(found[1].folder);
        assert_eq!(found[1].size, None);
        assert_eq!(found[1].modified, None);
    }

    #[test]
    fn rejects_truncated_or_lying_replies() {
        let buf = reply(&[("C:\\a", false, 1, 1)]);
        for cut in [0, 3, 19, 27, buf.len() - 1] {
            assert!(parse_reply(&buf[..cut]).is_err(), "cut at {cut}");
        }
        let mut lying = buf.clone();
        lying[4..8].copy_from_slice(&1_000_000u32.to_le_bytes());
        assert_eq!(parse_reply(&lying), Err(EverythingError::BadReply));
        let mut bad_offset = buf;
        bad_offset[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse_reply(&bad_offset), Err(EverythingError::BadReply));
    }

    #[test]
    fn query_layout() {
        let q = query_buffer(0x1234, REPLY_TAG | 7, "ab", 50);
        assert_eq!(read_u32(&q, 0), Some(0x1234));
        assert_eq!(read_u32(&q, 4), Some(REPLY_TAG | 7));
        assert_eq!(read_u32(&q, 16), Some(50));
        assert_eq!(&q[28..], &[b'a', 0, b'b', 0, 0, 0]);
    }

    /// Runs against a real Everything when it is running (skipped otherwise).
    #[test]
    #[ignore = "needs a running Everything that is not busy (it may be indexing a build); run with --ignored"]
    fn live_query_when_available() {
        if !is_running() {
            return;
        }
        let e = Everything::start().unwrap();
        let found = e
            .query("ext:exe explorer", 5, Duration::from_secs(3))
            .unwrap();
        assert!(!found.is_empty(), "Everything knows explorer.exe");
        assert!(found.len() <= 5);
        assert!(found.iter().all(|f| f.path.is_absolute()));
    }
}
