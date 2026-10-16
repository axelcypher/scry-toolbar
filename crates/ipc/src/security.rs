//! Who may use the pipe: the session and user SID in its name, the security descriptor that
//! admits only the current user and `SYSTEM`, and the check of the server a client talks to.

use std::ffi::c_void;
use std::io;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER,
    TokenIntegrityLevel, TokenUser,
};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::{PCWSTR, PWSTR};

/// `SECURITY_MANDATORY_MEDIUM_RID`: the integrity of normal processes of a user.
const MEDIUM_RID: u32 = 0x2000;

/// The Terminal Services session of this process (0 if it cannot be determined).
pub(crate) fn session_id() -> u32 {
    let mut id = 0u32;
    // SAFETY: `id` is a valid out pointer for the duration of the call.
    let ok = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &raw mut id) };
    if ok.is_err() { 0 } else { id }
}

fn to_io(e: windows::core::Error) -> io::Error {
    io::Error::other(e.message())
}

/// Closes a handle when dropped.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: the handle is owned by this value and closed exactly once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

fn sid_to_string(sid: PSID) -> io::Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: `sid` points to a valid SID owned by the caller; `text` is a valid out pointer.
    unsafe { ConvertSidToStringSidW(sid, &raw mut text) }.map_err(to_io)?;
    // SAFETY: on success `text` is a NUL terminated string allocated with LocalAlloc.
    let s = unsafe { text.to_string() }.map_err(|e| io::Error::other(e.to_string()));
    // SAFETY: frees the string returned by ConvertSidToStringSidW exactly once.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    s
}

/// Reads a token information class of variable size into an 8-byte aligned buffer.
fn token_information(token: HANDLE, class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u64>> {
    let mut len = 0u32;
    // SAFETY: asking for the size with no buffer is the documented pattern; the call fails with
    // ERROR_INSUFFICIENT_BUFFER and sets `len`.
    let _ = unsafe { GetTokenInformation(token, class, None, 0, &raw mut len) };
    if len == 0 {
        return Err(io::Error::other("GetTokenInformation returned no size"));
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` provides at least `len` writable, aligned bytes.
    unsafe {
        GetTokenInformation(
            token,
            class,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            len,
            &raw mut len,
        )
    }
    .map_err(to_io)?;
    Ok(buf)
}

fn token_user_sid(token: HANDLE) -> io::Result<String> {
    let buf = token_information(token, TokenUser)?;
    // SAFETY: the buffer holds the TOKEN_USER written above and is aligned for it.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    sid_to_string(user.User.Sid)
}

/// The RID of the token's integrity level (0x2000 medium, 0x3000 high, 0x1000 low).
fn token_integrity_rid(token: HANDLE) -> io::Result<u32> {
    let buf = token_information(token, TokenIntegrityLevel)?;
    // SAFETY: the buffer holds a TOKEN_MANDATORY_LABEL whose SID points into the buffer.
    let label = unsafe { &*buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>() };
    let sid = label.Label.Sid;
    // SAFETY: `sid` is a valid SID inside `buf`; the returned pointer is valid for reads.
    let count = unsafe { *GetSidSubAuthorityCount(sid) };
    if count == 0 {
        return Err(io::Error::other("integrity label without sub authority"));
    }
    // SAFETY: `count - 1` is a valid sub authority index of this SID.
    Ok(unsafe { *GetSidSubAuthority(sid, u32::from(count) - 1) })
}

fn process_token(pid: u32) -> io::Result<OwnedHandle> {
    // SAFETY: plain call; the returned handle is owned by OwnedHandle.
    let process = OwnedHandle(
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.map_err(to_io)?,
    );
    let mut token = HANDLE::default();
    // SAFETY: `process` is a valid process handle; `token` is a valid out pointer.
    unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &raw mut token) }.map_err(to_io)?;
    Ok(OwnedHandle(token))
}

/// The SID of the user running this process (`S-1-5-21-…`).
pub(crate) fn current_user_sid() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of the current process is valid; `token` is a valid out pointer.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.map_err(to_io)?;
    let token = OwnedHandle(token);
    token_user_sid(token.0)
}

/// Checks the server end of a connected client pipe: its process must run as the current user
/// at medium integrity or above. A pipe served by another user, by a sandboxed process or by a
/// process whose token cannot be read is refused (pipe squatting).
pub(crate) fn verify_server(pipe: HANDLE) -> Result<(), String> {
    let me = current_user_sid().map_err(|e| format!("cannot read this user's SID: {e}"))?;
    let mut pid = 0u32;
    // SAFETY: `pipe` is a valid pipe handle; `pid` is a valid out pointer.
    unsafe { GetNamedPipeServerProcessId(pipe, &raw mut pid) }
        .map_err(|e| format!("cannot identify the server of the pipe: {}", e.message()))?;
    let token = process_token(pid)
        .map_err(|e| format!("cannot check the server of the pipe (process {pid}): {e}"))?;
    let user = token_user_sid(token.0)
        .map_err(|e| format!("cannot check the server of the pipe (process {pid}): {e}"))?;
    if user != me {
        return Err(format!(
            "the pipe is served by another user (process {pid}); refusing to talk to it"
        ));
    }
    let rid = token_integrity_rid(token.0)
        .map_err(|e| format!("cannot check the server of the pipe (process {pid}): {e}"))?;
    if rid < MEDIUM_RID {
        return Err(format!(
            "the pipe is served by a sandboxed process (process {pid}); refusing to talk to it"
        ));
    }
    Ok(())
}

/// Checks the client of a connected server pipe beyond the DACL and the label: a client whose
/// token shows another user or an integrity below medium is refused. A client whose token Scry
/// may not read has more rights than Scry (elevated, or `SYSTEM`) and is served.
pub(crate) fn verify_client(pipe: HANDLE) -> Result<(), String> {
    let me = current_user_sid().map_err(|e| format!("cannot read this user's SID: {e}"))?;
    let mut pid = 0u32;
    // SAFETY: `pipe` is a valid, connected server pipe handle; `pid` is a valid out pointer.
    unsafe { GetNamedPipeClientProcessId(pipe, &raw mut pid) }
        .map_err(|e| format!("cannot identify the client: {}", e.message()))?;
    // A token this process may not read belongs to a process with more rights than Scry: an
    // elevated program of this user (`scryctl` from an administrator console) or `SYSTEM`. The
    // DACL and the label admit no one else, so such a client is served.
    let Ok(token) = process_token(pid) else {
        return Ok(());
    };
    let user = token_user_sid(token.0).map_err(|e| format!("cannot check client {pid}: {e}"))?;
    if user != me {
        return Err(format!("client {pid} runs as another user"));
    }
    let rid =
        token_integrity_rid(token.0).map_err(|e| format!("cannot check client {pid}: {e}"))?;
    if rid < MEDIUM_RID {
        return Err(format!("client {pid} runs below medium integrity"));
    }
    Ok(())
}

/// `SECURITY_ATTRIBUTES` that admit only the current user and `SYSTEM`, with a medium mandatory
/// label that forbids writing and reading up (`NWNR`): processes below medium integrity
/// (sandboxes) cannot open the pipe at all, not even to hold an instance.
pub(crate) struct PipeSecurity {
    attrs: SECURITY_ATTRIBUTES,
    descriptor: PSECURITY_DESCRIPTOR,
}

// SAFETY: the descriptor is immutable after creation and only read by the kernel.
unsafe impl Send for PipeSecurity {}
// SAFETY: as above; no interior mutability.
unsafe impl Sync for PipeSecurity {}

impl std::fmt::Debug for PipeSecurity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PipeSecurity")
    }
}

impl PipeSecurity {
    pub(crate) fn current_user() -> io::Result<Self> {
        let sid = current_user_sid()?;
        let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)S:(ML;;NWNR;;;ME)")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is NUL terminated and outlives the call; `descriptor` is a valid out
        // pointer; the descriptor is freed in Drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &raw mut descriptor,
                None,
            )
        }
        .map_err(to_io)?;
        let attrs = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        Ok(Self { attrs, descriptor })
    }

    /// The attributes for `CreateNamedPipeW`; valid while `self` lives.
    pub(crate) fn as_ptr(&self) -> *mut c_void {
        (&raw const self.attrs).cast_mut().cast()
    }
}

impl Drop for PipeSecurity {
    fn drop(&mut self) {
        if !self.descriptor.0.is_null() {
            // SAFETY: the descriptor was allocated by
            // ConvertStringSecurityDescriptorToSecurityDescriptorW with LocalAlloc; freed once.
            unsafe { LocalFree(Some(HLOCAL(self.descriptor.0))) };
        }
    }
}
