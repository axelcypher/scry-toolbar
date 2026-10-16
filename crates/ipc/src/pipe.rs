//! The named pipe: server (in `scry.exe`) and client (`scryctl`).

use std::io;
use std::os::windows::io::AsRawHandle;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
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

/// A client has this long to send its request, and to get a turn when all are busy.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Requests answered at the same time.
const MAX_ACTIVE: usize = 8;
/// Connections accepted at once (answered or waiting for their turn); more are closed at once,
/// so a flood of clients cannot use up the instances of the pipe.
const MAX_OPEN: usize = 32;
/// After an instance could not be created, the next attempt follows after this pause.
const RETRY: Duration = Duration::from_millis(200);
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

/// Counts an accepted connection while it lives.
struct Open(Arc<AtomicUsize>);

impl Drop for Open {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Serves `name` until `cancel` fires. Fails at once only if the name is already taken (by
/// another Scry, or by a process that wants to receive Scry's requests); after that nothing a
/// client does ends the server: an instance that cannot be created is tried again, clients
/// beyond [`MAX_OPEN`] are closed, and a client has [`REQUEST_TIMEOUT`] from connecting to get
/// its turn and send its request.
pub async fn serve_at(
    name: &str,
    handler: Arc<dyn Handler>,
    cancel: CancellationToken,
) -> io::Result<()> {
    let security = PipeSecurity::current_user()?;
    let mut server = create(name, &security, true)?;
    let active = Arc::new(Semaphore::new(MAX_ACTIVE));
    let open = Arc::new(AtomicUsize::new(0));
    loop {
        let connected = tokio::select! {
            () = cancel.cancelled() => return Ok(()),
            connected = server.connect() => connected,
        };
        // The next instance listens before the connected one is served: a client never finds
        // the name without an instance (that would read as "Scry is not running").
        let next = loop {
            match create(name, &security, false) {
                Ok(next) => break next,
                Err(e) => {
                    tracing::warn!(error = %e, "cannot open another IPC instance; trying again");
                    tokio::select! {
                        () = cancel.cancelled() => return Ok(()),
                        () = tokio::time::sleep(RETRY) => {}
                    }
                }
            }
        };
        let client = std::mem::replace(&mut server, next);
        if let Err(e) = connected {
            tracing::debug!(error = %e, "IPC connection failed");
            continue;
        }
        if open.fetch_add(1, Ordering::SeqCst) >= MAX_OPEN {
            open.fetch_sub(1, Ordering::SeqCst);
            tracing::debug!("too many IPC connections; one closed");
            continue;
        }
        let guard = Open(open.clone());
        let (handler, active) = (handler.clone(), active.clone());
        // One deadline from the connection on, for waiting for a turn and reading the request
        // together: a silent client holds its place for REQUEST_TIMEOUT at most.
        let deadline = tokio::time::Instant::now() + REQUEST_TIMEOUT;
        tokio::spawn(async move {
            let _open = guard;
            let mut client = client;
            if let Err(e) = security::verify_client(HANDLE(client.as_raw_handle())) {
                tracing::debug!(error = %e, "IPC client refused");
                // Said, not just closed: the client would take a silent close for "no room".
                let _ = write_frame(&mut client, &Response::error("refused", e)).await;
                return;
            }
            let Ok(Ok(_turn)) = tokio::time::timeout_at(deadline, active.acquire_owned()).await
            else {
                return;
            };
            if let Err(e) = answer(client, handler.as_ref(), deadline).await {
                tracing::debug!(error = %e, "IPC request failed");
            }
        });
    }
}

fn create(name: &str, security: &PipeSecurity, first: bool) -> io::Result<NamedPipeServer> {
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true)
        .pipe_mode(PipeMode::Byte)
        // Room for the open connections, the listening instance and some being closed.
        .max_instances(MAX_OPEN + 8)
        .in_buffer_size(16 * 1024)
        .out_buffer_size(64 * 1024);
    // SAFETY: the attributes and their descriptor live in `security`, which outlives the call.
    unsafe { options.create_with_security_attributes_raw(name, security.as_ptr()) }
}

/// Reads one request, answers it and waits for the client to close (closing first could drop
/// the answer).
async fn answer(
    mut pipe: NamedPipeServer,
    handler: &dyn Handler,
    deadline: tokio::time::Instant,
) -> io::Result<()> {
    let line = {
        let mut reader = BufReader::new(&mut pipe);
        tokio::time::timeout_at(deadline, read_frame(&mut reader, MAX_REQUEST)).await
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
    tokio::time::timeout(timeout, async {
        loop {
            match exchange(name, request).await {
                // Closed before it read the request (it serves as many clients as it can at
                // once and closes the rest): try again within the time limit.
                Err(Attempt::Closed) => tokio::time::sleep(Duration::from_millis(50)).await,
                Err(Attempt::Failed(e)) => return Err(e),
                Ok(response) => return Ok(response),
            }
        }
    })
    .await
    .unwrap_or(Err(ClientError::Timeout))
}

/// Why an exchange did not get an answer.
enum Attempt {
    /// The server closed the connection before it answered anything.
    Closed,
    Failed(ClientError),
}

impl From<ClientError> for Attempt {
    fn from(e: ClientError) -> Self {
        Self::Failed(e)
    }
}

fn closed(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset | io::ErrorKind::UnexpectedEof
    )
}

async fn exchange(name: &str, request: &Request) -> Result<Response, Attempt> {
    let mut pipe = open(name).await?;
    security::verify_server(HANDLE(pipe.as_raw_handle())).map_err(ClientError::Refused)?;
    if let Err(e) = write_frame(&mut pipe, request).await {
        return Err(if closed(&e) {
            Attempt::Closed
        } else {
            ClientError::Io(e).into()
        });
    }
    let mut reader = BufReader::new(&mut pipe);
    let line = match read_frame(&mut reader, MAX_RESPONSE).await {
        Ok(Some(line)) => line,
        Ok(None) => return Err(Attempt::Closed),
        Err(e) if closed(&e) => return Err(Attempt::Closed),
        Err(e) => return Err(ClientError::Protocol(e.to_string()).into()),
    };
    serde_json::from_slice(&line).map_err(|e| ClientError::Protocol(e.to_string()).into())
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
