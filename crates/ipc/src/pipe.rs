//! The named pipe: server (in `scry.exe`) and client (`scryctl`).

use std::io;
use std::os::windows::io::AsRawHandle;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, BufReader};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, PipeMode, ServerOptions,
};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use windows::Win32::Foundation::HANDLE;

use crate::security::{self, PipeSecurity};
use crate::{ClientError, MAX_REQUEST, MAX_RESPONSE, Request, Response, read_frame, write_frame};

/// A client has this long to send its request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Connections served at the same time; more wait for a free slot.
const MAX_CONNECTIONS: usize = 8;
/// `ERROR_PIPE_BUSY`: all instances are in use, try again.
const ERROR_PIPE_BUSY: i32 = 231;
/// `ERROR_FILE_NOT_FOUND`: nobody serves the pipe.
const ERROR_FILE_NOT_FOUND: i32 = 2;
/// `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`: the server may identify the client but
/// not act as it.
const QOS_IDENTIFICATION: u32 = 0x0010_0000 | 0x0001_0000;

/// The pipe of the current user in the current session.
pub fn pipe_name() -> io::Result<String> {
    Ok(format!(
        r"\\.\pipe\scry-{}-{}",
        security::session_id(),
        security::current_user_sid()?
    ))
}

/// Answers requests.
#[async_trait::async_trait]
pub trait Handler: Send + Sync + 'static {
    async fn handle(&self, request: Request) -> Response;
}

/// Serves [`pipe_name`] until `cancel` fires.
pub async fn serve(handler: Arc<dyn Handler>, cancel: CancellationToken) -> io::Result<()> {
    serve_at(&pipe_name()?, handler, cancel).await
}

/// Serves `name` until `cancel` fires. Fails at once if the name is already taken (by another
/// Scry, or by a process that wants to receive Scry's requests).
pub async fn serve_at(
    name: &str,
    handler: Arc<dyn Handler>,
    cancel: CancellationToken,
) -> io::Result<()> {
    let security = PipeSecurity::current_user()?;
    let mut server = create(name, &security, true)?;
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        tokio::select! {
            () = cancel.cancelled() => return Ok(()),
            connected = server.connect() => {
                if let Err(e) = connected {
                    tracing::debug!(error = %e, "IPC connection failed");
                    server = create(name, &security, false)?;
                    continue;
                }
            }
        }
        let client = std::mem::replace(&mut server, create(name, &security, false)?);
        let Ok(slot) = slots.clone().acquire_owned().await else {
            return Ok(());
        };
        let handler = handler.clone();
        tokio::spawn(async move {
            if let Err(e) = answer(client, handler.as_ref()).await {
                tracing::debug!(error = %e, "IPC request failed");
            }
            drop(slot);
        });
    }
}

fn create(name: &str, security: &PipeSecurity, first: bool) -> io::Result<NamedPipeServer> {
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .pipe_mode(PipeMode::Byte)
        .max_instances(MAX_CONNECTIONS + 1)
        .in_buffer_size(16 * 1024)
        .out_buffer_size(64 * 1024);
    // SAFETY: the attributes and their descriptor live in `security`, which outlives the call.
    unsafe { options.create_with_security_attributes_raw(name, security.as_ptr()) }
}

/// Reads one request, answers it and waits for the client to close (closing first could drop
/// the answer).
async fn answer(mut pipe: NamedPipeServer, handler: &dyn Handler) -> io::Result<()> {
    let line = {
        let mut reader = BufReader::new(&mut pipe);
        tokio::time::timeout(REQUEST_TIMEOUT, read_frame(&mut reader, MAX_REQUEST)).await
    };
    let response = match line {
        Err(_) => return Ok(()),
        Ok(Ok(None)) => return Ok(()),
        Ok(Err(e)) if e.kind() == io::ErrorKind::InvalidData => {
            Response::error("too-large", "the request is too large")
        }
        Ok(Err(e)) => return Err(e),
        Ok(Ok(Some(line))) => match serde_json::from_slice::<Request>(&line) {
            Ok(request) => handler.handle(request).await,
            Err(e) => Response::error("bad-request", format!("not a request: {e}")),
        },
    };
    write_frame(&mut pipe, &response).await?;
    let mut rest = [0u8; 256];
    let _ = tokio::time::timeout(Duration::from_secs(2), pipe.read(&mut rest)).await;
    Ok(())
}

/// Sends `request` to the running Scry and returns its answer.
pub async fn request(request: &Request, timeout: Duration) -> Result<Response, ClientError> {
    request_at(&pipe_name()?, request, timeout).await
}

/// Sends `request` to the server of `name`.
pub async fn request_at(
    name: &str,
    request: &Request,
    timeout: Duration,
) -> Result<Response, ClientError> {
    tokio::time::timeout(timeout, exchange(name, request))
        .await
        .unwrap_or(Err(ClientError::Timeout))
}

async fn exchange(name: &str, request: &Request) -> Result<Response, ClientError> {
    let mut pipe = open(name).await?;
    security::verify_server(HANDLE(pipe.as_raw_handle())).map_err(ClientError::Refused)?;
    write_frame(&mut pipe, request).await?;
    let mut reader = BufReader::new(&mut pipe);
    let line = read_frame(&mut reader, MAX_RESPONSE)
        .await
        .map_err(|e| ClientError::Protocol(e.to_string()))?
        .ok_or_else(|| ClientError::Protocol("the connection closed without an answer".into()))?;
    serde_json::from_slice(&line).map_err(|e| ClientError::Protocol(e.to_string()))
}

async fn open(name: &str) -> Result<NamedPipeClient, ClientError> {
    loop {
        match ClientOptions::new()
            .security_qos_flags(QOS_IDENTIFICATION)
            .open(name)
        {
            Ok(pipe) => return Ok(pipe),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND) => {
                return Err(ClientError::NotRunning);
            }
            Err(e) => return Err(e.into()),
        }
    }
}
