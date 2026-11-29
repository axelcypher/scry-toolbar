//! Windows Credential Manager (generic credentials).
//!
//! Scry stores secrets as generic credentials of the signed-in user with persistence
//! `LOCAL_MACHINE` (kept across sign-ins on this PC, not roaming). The target name is the text
//! after `credman:` verbatim, so credentials created with `cmdkey /generic:<name> /pass` or other
//! tools can be referenced as well.
//!
//! The password blob is written as UTF-16LE like `cmdkey` does; reading accepts UTF-16LE and
//! UTF-8 (used by Git Credential Manager and others).

use parking_lot::Mutex;
use std::collections::BTreeMap;

use zeroize::Zeroizing;

use crate::error::SecretError;
use crate::secret::SecretString;

/// Maximum size of a credential blob (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
pub const MAX_BLOB_BYTES: usize = 5 * 512;

/// Prefix of the credentials Scry writes; the settings window and `scryctl` change no others.
pub const SCRY_PREFIX: &str = "scry/";

/// User name of the credentials Scry writes under its own prefix.
pub const SCRY_USER: &str = "scry";

/// `target` without surrounding blanks if Scry may write or delete it: it starts with
/// [`SCRY_PREFIX`], has a name after it and no line breaks.
pub fn scry_target(target: &str) -> Option<&str> {
    let t = target.trim();
    match t.strip_prefix(SCRY_PREFIX) {
        Some(rest) if !rest.trim().is_empty() && !t.contains(['\r', '\n']) => Some(t),
        _ => None,
    }
}

/// Metadata of a stored credential (never the secret).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CredentialInfo {
    pub target: String,
    pub user_name: Option<String>,
    pub comment: Option<String>,
}

/// Storage for named secrets.
pub trait CredentialStore: Send + Sync + std::fmt::Debug {
    /// Reads a secret; `Ok(None)` if no credential has this target.
    fn read(&self, target: &str) -> Result<Option<SecretString>, SecretError>;
    /// Creates or replaces a secret with the user name [`SCRY_USER`].
    fn write(
        &self,
        target: &str,
        secret: &SecretString,
        comment: Option<&str>,
    ) -> Result<(), SecretError> {
        self.write_as(target, secret, comment, SCRY_USER)
    }
    /// Creates or replaces a secret with the given user name (`latinum` for entries under the
    /// shared rule, see [`scry_config::standard`]).
    fn write_as(
        &self,
        target: &str,
        secret: &SecretString,
        comment: Option<&str>,
        user: &str,
    ) -> Result<(), SecretError>;
    /// Deletes a secret; `Ok(false)` if it did not exist.
    fn delete(&self, target: &str) -> Result<bool, SecretError>;
    /// Lists credentials whose target starts with `prefix` (case-insensitive).
    fn list(&self, prefix: &str) -> Result<Vec<CredentialInfo>, SecretError>;
}

/// Decodes a credential blob: UTF-16LE if it looks like UTF-16 text, else UTF-8.
pub fn decode_blob(bytes: &[u8]) -> Result<String, SecretError> {
    let utf16 = || -> Option<String> {
        let (pairs, rest) = bytes.as_chunks::<2>();
        if !rest.is_empty() {
            return None;
        }
        // Intermediate copies of the secret are wiped when dropped.
        let mut units: Zeroizing<Vec<u16>> =
            Zeroizing::new(pairs.iter().map(|p| u16::from_le_bytes(*p)).collect());
        while units.last() == Some(&0) {
            units.pop();
        }
        String::from_utf16(&units).ok()
    };
    // ASCII text in UTF-16 has a zero in every other byte; UTF-8 text never contains zeros.
    if bytes.contains(&0)
        && let Some(s) = utf16()
    {
        return Ok(s);
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_owned());
    }
    utf16().ok_or(SecretError::Encoding)
}

/// Encodes a secret as UTF-16LE.
pub fn encode_blob(secret: &str) -> Result<Zeroizing<Vec<u8>>, SecretError> {
    let bytes: Zeroizing<Vec<u8>> =
        Zeroizing::new(secret.encode_utf16().flat_map(u16::to_le_bytes).collect());
    if bytes.len() > MAX_BLOB_BYTES {
        return Err(SecretError::TooLarge {
            max: MAX_BLOB_BYTES / 2,
        });
    }
    Ok(bytes)
}

fn check_target(target: &str) -> Result<(), SecretError> {
    if target.is_empty() || target.len() > 256 || target.contains('\0') {
        return Err(SecretError::InvalidTarget(target.to_owned()));
    }
    Ok(())
}

/// In-memory store for tests and non-Windows development builds.
#[derive(Debug, Default)]
pub struct MemoryStore {
    entries: Mutex<BTreeMap<String, Stored>>,
}

#[derive(Debug)]
struct Stored {
    secret: SecretString,
    comment: Option<String>,
    user: String,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CredentialStore for MemoryStore {
    fn read(&self, target: &str) -> Result<Option<SecretString>, SecretError> {
        check_target(target)?;
        Ok(self
            .entries
            .lock()
            .get(&target.to_lowercase())
            .map(|s| s.secret.clone()))
    }

    fn write_as(
        &self,
        target: &str,
        secret: &SecretString,
        comment: Option<&str>,
        user: &str,
    ) -> Result<(), SecretError> {
        check_target(target)?;
        encode_blob(secret.expose())?;
        self.entries.lock().insert(
            target.to_lowercase(),
            Stored {
                secret: secret.clone(),
                comment: comment.map(str::to_owned),
                user: user.to_owned(),
            },
        );
        Ok(())
    }

    fn delete(&self, target: &str) -> Result<bool, SecretError> {
        check_target(target)?;
        Ok(self.entries.lock().remove(&target.to_lowercase()).is_some())
    }

    fn list(&self, prefix: &str) -> Result<Vec<CredentialInfo>, SecretError> {
        let prefix = prefix.to_lowercase();
        Ok(self
            .entries
            .lock()
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(k, s)| CredentialInfo {
                target: k.clone(),
                user_name: Some(s.user.clone()),
                comment: s.comment.clone(),
            })
            .collect())
    }
}

/// The store of the current platform: the Credential Manager on Windows, memory elsewhere.
pub fn platform_store() -> Box<dyn CredentialStore> {
    #[cfg(windows)]
    {
        Box::new(windows_store::WindowsStore)
    }
    #[cfg(not(windows))]
    {
        Box::new(MemoryStore::new())
    }
}

#[cfg(windows)]
pub use windows_store::WindowsStore;

#[cfg(windows)]
mod windows_store {
    use windows::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME};
    use windows::Win32::Security::Credentials::{
        CRED_ENUMERATE_FLAGS, CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        CREDENTIALW, CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW,
    };
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    use super::{CredentialInfo, CredentialStore, check_target, decode_blob, encode_blob};
    use crate::error::SecretError;
    use crate::secret::SecretString;

    /// The Windows Credential Manager of the signed-in user.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct WindowsStore;

    fn platform_error(op: &'static str, e: &windows::core::Error) -> SecretError {
        SecretError::Platform {
            op,
            detail: e.message(),
        }
    }

    fn is_not_found(e: &windows::core::Error) -> bool {
        e.code() == ERROR_NOT_FOUND.to_hresult()
    }

    /// Reads a NUL-terminated wide string; `None` for null pointers.
    ///
    /// # Safety
    /// `p` must be null or point to a NUL-terminated UTF-16 string that stays valid for the call.
    unsafe fn wide(p: PWSTR) -> Option<String> {
        if p.is_null() {
            None
        } else {
            // SAFETY: guaranteed by the caller.
            unsafe { p.to_string() }.ok()
        }
    }

    impl CredentialStore for WindowsStore {
        fn read(&self, target: &str) -> Result<Option<SecretString>, SecretError> {
            check_target(target)?;
            let name = HSTRING::from(target);
            let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `name` is a valid NUL-terminated wide string; `cred` receives a buffer
            // allocated by the system, freed below with `CredFree`.
            let result = unsafe { CredReadW(&name, CRED_TYPE_GENERIC, None, &mut cred) };
            if let Err(e) = result {
                return if is_not_found(&e) {
                    Ok(None)
                } else {
                    Err(platform_error("CredReadW", &e))
                };
            }
            // SAFETY: on success `cred` points to a valid CREDENTIALW whose blob pointer and size
            // describe readable memory owned by the same allocation.
            let decoded = unsafe {
                let c = &*cred;
                let blob = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
                };
                let decoded = decode_blob(blob);
                // Wipe the system's copy before giving the buffer back.
                if !c.CredentialBlob.is_null() && c.CredentialBlobSize != 0 {
                    std::ptr::write_bytes(c.CredentialBlob, 0, c.CredentialBlobSize as usize);
                }
                CredFree(cred.cast());
                decoded
            };
            decoded.map(|s| Some(SecretString::new(s)))
        }

        fn write_as(
            &self,
            target: &str,
            secret: &SecretString,
            comment: Option<&str>,
            user: &str,
        ) -> Result<(), SecretError> {
            check_target(target)?;
            let mut blob = encode_blob(secret.expose())?;
            let name = HSTRING::from(target);
            let comment = comment.map(HSTRING::from);
            let user = HSTRING::from(user);
            let cred = CREDENTIALW {
                Flags: CRED_FLAGS(0),
                Type: CRED_TYPE_GENERIC,
                TargetName: PWSTR(name.as_ptr().cast_mut()),
                Comment: comment
                    .as_ref()
                    .map_or(PWSTR::null(), |c| PWSTR(c.as_ptr().cast_mut())),
                LastWritten: FILETIME::default(),
                CredentialBlobSize: u32::try_from(blob.len()).map_err(|_| {
                    SecretError::TooLarge {
                        max: super::MAX_BLOB_BYTES / 2,
                    }
                })?,
                CredentialBlob: blob.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                AttributeCount: 0,
                Attributes: std::ptr::null_mut(),
                TargetAlias: PWSTR::null(),
                UserName: PWSTR(user.as_ptr().cast_mut()),
            };
            // SAFETY: every pointer in `cred` refers to memory (`name`, `comment`, `user`,
            // `blob`) that outlives the call; CredWriteW copies the data.
            unsafe { CredWriteW(&cred, 0) }.map_err(|e| platform_error("CredWriteW", &e))
        }

        fn delete(&self, target: &str) -> Result<bool, SecretError> {
            check_target(target)?;
            let name = HSTRING::from(target);
            // SAFETY: `name` is a valid NUL-terminated wide string.
            match unsafe { CredDeleteW(&name, CRED_TYPE_GENERIC, None) } {
                Ok(()) => Ok(true),
                Err(e) if is_not_found(&e) => Ok(false),
                Err(e) => Err(platform_error("CredDeleteW", &e)),
            }
        }

        fn list(&self, prefix: &str) -> Result<Vec<CredentialInfo>, SecretError> {
            // The filter supports a trailing '*'; an empty prefix lists everything.
            let filter = HSTRING::from(format!("{prefix}*"));
            let filter_ptr = if prefix.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(filter.as_ptr())
            };
            let mut count = 0u32;
            let mut creds: *mut *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `filter` outlives the call; the system allocates `creds`, freed below.
            let result = unsafe {
                CredEnumerateW(
                    filter_ptr,
                    Some(CRED_ENUMERATE_FLAGS(0)),
                    &mut count,
                    &mut creds,
                )
            };
            if let Err(e) = result {
                return if is_not_found(&e) {
                    Ok(Vec::new())
                } else {
                    Err(platform_error("CredEnumerateW", &e))
                };
            }
            let mut out = Vec::with_capacity(count as usize);
            // SAFETY: on success `creds` points to `count` valid CREDENTIALW pointers.
            unsafe {
                for i in 0..count as usize {
                    let c = &**creds.add(i);
                    if c.Type != CRED_TYPE_GENERIC {
                        continue;
                    }
                    if let Some(target) = wide(c.TargetName) {
                        out.push(CredentialInfo {
                            target,
                            user_name: wide(c.UserName),
                            comment: wide(c.Comment),
                        });
                    }
                }
                CredFree(creds.cast());
            }
            out.sort_by_key(|c| c.target.to_lowercase());
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_round_trip_and_detection() {
        let enc = encode_blob("pässwörd-✓").unwrap();
        assert_eq!(decode_blob(&enc).unwrap(), "pässwörd-✓");
        // UTF-8 as written by other tools.
        assert_eq!(decode_blob("plain-utf8".as_bytes()).unwrap(), "plain-utf8");
        assert_eq!(decode_blob("äöü".as_bytes()).unwrap(), "äöü");
        // Trailing NUL written by some tools.
        let mut nul = encode_blob("abc").unwrap();
        nul.extend_from_slice(&[0, 0]);
        assert_eq!(decode_blob(&nul).unwrap(), "abc");
        assert_eq!(decode_blob(&[]).unwrap(), "");
    }

    #[test]
    fn too_large_is_rejected() {
        assert!(matches!(
            encode_blob(&"x".repeat(1281)),
            Err(SecretError::TooLarge { .. })
        ));
        assert!(encode_blob(&"x".repeat(1280)).is_ok());
    }

    #[test]
    fn memory_store_behaves_like_the_contract() {
        let s = MemoryStore::new();
        assert_eq!(s.read("scry/a").unwrap(), None);
        s.write("scry/a", &SecretString::new("1"), Some("c"))
            .unwrap();
        s.write("Scry/B", &SecretString::new("2"), None).unwrap();
        assert_eq!(s.read("SCRY/A").unwrap().unwrap().expose(), "1");
        assert_eq!(s.list("scry/").unwrap().len(), 2);
        assert_eq!(
            s.list("scry/a").unwrap()[0].user_name.as_deref(),
            Some("scry")
        );
        s.write_as("apps/x/F", &SecretString::new("3"), None, "latinum")
            .unwrap();
        assert_eq!(
            s.list("apps/").unwrap()[0].user_name.as_deref(),
            Some("latinum")
        );
        assert!(s.delete("scry/a").unwrap());
        assert!(!s.delete("scry/a").unwrap());
        assert!(matches!(s.read(""), Err(SecretError::InvalidTarget(_))));
    }

    /// Writes, reads, lists and deletes a real credential of the current user.
    #[cfg(windows)]
    #[test]
    fn windows_store_round_trip() {
        let store = WindowsStore;
        let target = format!("scry-test/{}-{}", std::process::id(), line!());
        let value = SecretString::new("t0ken-ä✓");
        store.write(&target, &value, Some("scry test")).unwrap();
        assert_eq!(store.read(&target).unwrap().unwrap(), value);
        let listed = store.list("scry-test/").unwrap();
        let entry = listed
            .iter()
            .find(|c| c.target.eq_ignore_ascii_case(&target))
            .unwrap();
        assert_eq!(entry.comment.as_deref(), Some("scry test"));
        assert!(store.delete(&target).unwrap());
        assert_eq!(store.read(&target).unwrap(), None);
        assert!(!store.delete(&target).unwrap());
    }
}
