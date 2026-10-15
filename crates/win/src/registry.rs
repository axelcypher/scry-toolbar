//! Small helpers for values under `HKEY_CURRENT_USER`.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::HSTRING;

fn check(code: WIN32_ERROR, what: &str) -> Result<bool, String> {
    if code.is_ok() {
        Ok(true)
    } else if code == ERROR_FILE_NOT_FOUND {
        Ok(false)
    } else {
        Err(format!(
            "{what}: {}",
            windows::core::Error::from(code.to_hresult()).message()
        ))
    }
}

/// Reads a `REG_DWORD`; `None` if the key or value does not exist.
pub fn read_dword(key: &str, value: &str) -> Result<Option<u32>, String> {
    let mut data = 0u32;
    let mut size = u32::try_from(std::mem::size_of::<u32>()).unwrap_or(4);
    // SAFETY: `data` is a writable u32 and `size` holds its size, as RegGetValueW requires.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&raw mut size),
        )
    };
    Ok(check(code, "RegGetValueW")?.then_some(data))
}

/// Reads a `REG_BINARY`; `None` if the key or value does not exist.
pub fn read_binary(key: &str, value: &str) -> Result<Option<Vec<u8>>, String> {
    let mut buf = vec![0u8; 64];
    let mut size = u32::try_from(buf.len()).unwrap_or(64);
    // SAFETY: `buf` is writable for `size` bytes.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if !check(code, "RegGetValueW")? {
        return Ok(None);
    }
    buf.truncate(size as usize);
    Ok(Some(buf))
}

/// Reads a `REG_SZ`; `None` if the key or value does not exist.
pub fn read_string(key: &str, value: &str) -> Result<Option<String>, String> {
    let mut buf = vec![0u16; 1024];
    let mut size = u32::try_from(buf.len() * 2).unwrap_or(2048);
    // SAFETY: `buf` is writable for `size` bytes.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if !check(code, "RegGetValueW")? {
        return Ok(None);
    }
    let chars = (size as usize / 2).saturating_sub(1);
    Ok(Some(String::from_utf16_lossy(&buf[..chars.min(buf.len())])))
}

/// Writes a `REG_SZ`, creating the key if needed.
pub fn write_string(key: &str, value: &str, data: &str) -> Result<(), String> {
    let wide: Vec<u16> = data.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = u32::try_from(wide.len() * 2).map_err(|_| "value too long".to_owned())?;
    write_raw(key, value, REG_SZ, wide.as_ptr().cast(), bytes)
}

fn write_raw(
    key: &str,
    value: &str,
    kind: REG_VALUE_TYPE,
    data: *const core::ffi::c_void,
    bytes: u32,
) -> Result<(), String> {
    // SAFETY: `data` points to `bytes` readable bytes owned by the caller for the call.
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(value),
            kind.0,
            Some(data),
            bytes,
        )
    };
    check(code, "RegSetKeyValueW").map(|_| ())
}

/// Deletes a value; `Ok(false)` if it did not exist.
pub fn delete_value(key: &str, value: &str) -> Result<bool, String> {
    // SAFETY: both strings are valid NUL-terminated wide strings for the call.
    let code = unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(value),
        )
    };
    check(code, "RegDeleteKeyValueW")
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = r"Software\Scry\Tests";

    #[test]
    fn string_round_trip() {
        let name = format!("t{}", std::process::id());
        write_string(KEY, &name, "wert ✓").unwrap();
        assert_eq!(read_string(KEY, &name).unwrap().as_deref(), Some("wert ✓"));
        assert!(delete_value(KEY, &name).unwrap());
        assert_eq!(read_string(KEY, &name).unwrap(), None);
        assert!(!delete_value(KEY, &name).unwrap());
    }

    #[test]
    fn missing_values_are_none() {
        assert_eq!(read_dword(r"Software\Scry\Nope", "x").unwrap(), None);
        assert_eq!(read_binary(r"Software\Scry\Nope", "x").unwrap(), None);
    }
}
