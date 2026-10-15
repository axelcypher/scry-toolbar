//! Clipboard text.

use std::thread;
use std::time::Duration;

use scry_core::{PlatformError, PlatformErrorKind};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::w;

/// Another program may hold the clipboard for a moment; retry this often.
const OPEN_ATTEMPTS: u32 = 10;

/// Closes the clipboard when dropped.
struct Open;

impl Open {
    fn acquire() -> Result<Self, PlatformError> {
        for attempt in 0..OPEN_ATTEMPTS {
            // SAFETY: OpenClipboard without an owner window is allowed; it is closed by Drop.
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Self);
            }
            thread::sleep(Duration::from_millis(15 * u64::from(attempt + 1)));
        }
        Err(PlatformError::new(PlatformErrorKind::ClipboardBusy))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: the clipboard was opened by `acquire` on this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Copies `text`. With `sensitive`, the text is kept out of the clipboard history (Win+V) and
/// cloud clipboard, as password managers do.
pub fn set_text(text: &str, sensitive: bool) -> Result<(), PlatformError> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let _open = Open::acquire()?;
    // SAFETY: the clipboard is open (guard above).
    unsafe { EmptyClipboard() }.map_err(|e| PlatformError::failed(e.message()))?;
    put(CF_UNICODETEXT.0.into(), bytes_of(&wide))?;
    if sensitive {
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("CanIncludeInClipboardHistory"),
            w!("CanUploadToCloudClipboard"),
        ] {
            // SAFETY: `name` is a static NUL-terminated wide string.
            let format = unsafe { RegisterClipboardFormatW(name) };
            if format != 0 {
                // A DWORD 0 means "no" for the two "Can…" formats; the first only needs presence.
                put(format, &0u32.to_le_bytes())?;
            }
        }
    }
    Ok(())
}

fn bytes_of(wide: &[u16]) -> &[u8] {
    // SAFETY: u16 has no padding; the slice covers exactly the memory of `wide`.
    unsafe { std::slice::from_raw_parts(wide.as_ptr().cast(), std::mem::size_of_val(wide)) }
}

/// Puts one format; the clipboard must be open.
fn put(format: u32, data: &[u8]) -> Result<(), PlatformError> {
    // SAFETY: allocating movable global memory of the needed size.
    let mem: HGLOBAL = unsafe { GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)) }
        .map_err(|e| PlatformError::failed(e.message()))?;
    // SAFETY: `mem` is a valid movable allocation of at least `data.len()` bytes; it is locked,
    // written and unlocked before ownership passes to the clipboard.
    unsafe {
        let ptr = GlobalLock(mem);
        if ptr.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(PlatformError::failed("GlobalLock"));
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr.cast::<u8>(), data.len());
        let _ = GlobalUnlock(mem);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(mem.0))) {
            // Ownership did not pass to the clipboard: free it ourselves.
            let _ = GlobalFree(Some(mem));
            return Err(PlatformError::failed(e.message()));
        }
    }
    Ok(())
}

/// Reads clipboard text (used by tests and the "paste into query" feature).
pub fn get_text() -> Result<Option<String>, PlatformError> {
    let _open = Open::acquire()?;
    // SAFETY: the clipboard is open; the handle is only read while locked.
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0.into()).is_err() {
            return Ok(None);
        }
        let handle = GetClipboardData(CF_UNICODETEXT.0.into())
            .map_err(|e| PlatformError::failed(e.message()))?;
        let mem = HGLOBAL(handle.0);
        let ptr = GlobalLock(mem).cast::<u16>();
        if ptr.is_null() {
            return Ok(None);
        }
        // Never read past the allocation, even if another program forgot the terminator.
        let max = GlobalSize(mem) / 2;
        let mut len = 0usize;
        while len < max && *ptr.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        let _ = GlobalUnlock(mem);
        Ok(Some(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses the real clipboard of the session; restores the previous text afterwards.
    #[test]
    fn round_trip() {
        let previous = get_text().ok().flatten();
        set_text("scry clipboard test ✓", true).unwrap();
        assert_eq!(
            get_text().unwrap().as_deref(),
            Some("scry clipboard test ✓")
        );
        if let Some(p) = previous {
            let _ = set_text(&p, false);
        }
    }
}
