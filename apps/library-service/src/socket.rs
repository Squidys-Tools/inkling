//! Where the service listens, matching `apps/desktop/src/service/address.ts`: a socket in
//! the library folder or, on Windows, a named pipe named from it.

use sha2::{Digest, Sha256};
use std::io;
use std::path::{Component, Path, PathBuf};
use tokio::io::{AsyncRead, AsyncWrite};

/// As Node's `path.resolve`: absolute, with `.` and `..` taken out by their names.
pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut resolved = PathBuf::new();
    for component in std::path::absolute(path)?.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other),
        }
    }
    Ok(resolved)
}

fn library_id(library_directory: &Path) -> String {
    let mut name = library_directory.to_string_lossy().into_owned();
    // Windows paths ignore case, so two spellings of one library must meet at one pipe.
    if cfg!(windows) {
        name = name.to_lowercase();
    }
    Sha256::digest(name.as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A connected client, whichever kind of socket it came by.
pub trait Stream: AsyncRead + AsyncWrite + Unpin {}
impl<S: AsyncRead + AsyncWrite + Unpin> Stream for S {}

#[cfg(unix)]
fn address(library_directory: &Path) -> io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};

    // A Unix socket's path has to fit in `sockaddr_un`: 104 bytes on macOS, 108 on Linux.
    const MAX_SOCKET_PATH_BYTES: usize = 100;
    let address = library_directory.join("service.sock");
    if address.as_os_str().len() > MAX_SOCKET_PATH_BYTES {
        // SAFETY: getuid has no preconditions and cannot fail.
        let user = unsafe { libc::getuid() };
        let folder = std::env::temp_dir().join(format!("inkling-{user}"));
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&folder)?;
        let found = std::fs::symlink_metadata(&folder)?;
        if !found.is_dir() || found.uid() != user {
            return Err(io::Error::other(
                "the folder for inkling's socket belongs to someone else",
            ));
        }
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
        return Ok(folder.join(format!("{}.sock", library_id(library_directory))));
    }
    Ok(address)
}

#[cfg(windows)]
fn address(library_directory: &Path) -> String {
    format!(r"\\.\pipe\inkling-{}", library_id(library_directory))
}

/// Reaches the service that has this library, for the `inkling` command.
#[allow(dead_code)]
pub async fn connect(library_directory: &Path) -> io::Result<Box<dyn Stream>> {
    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(address(library_directory)?).await?;
    #[cfg(windows)]
    let stream =
        tokio::net::windows::named_pipe::ClientOptions::new().open(address(library_directory))?;
    Ok(Box::new(stream))
}

/// This library's address, held. Whoever has it has the library too, and another service that
/// finds it taken leaves the library alone.
#[cfg(unix)]
pub struct Listener {
    listener: tokio::net::UnixListener,
    address: PathBuf,
}

#[cfg(unix)]
impl Listener {
    /// `None` when another service has this library.
    pub async fn bind(library_directory: &Path) -> io::Result<Option<Self>> {
        use std::os::unix::fs::PermissionsExt;
        use tokio::net::{UnixListener, UnixStream};

        let address = address(library_directory)?;
        let listener = match UnixListener::bind(&address) {
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
                // Another service has it, or a socket was left by one that crashed.
                if UnixStream::connect(&address).await.is_ok() {
                    return Ok(None);
                }
                std::fs::remove_file(&address)?;
                UnixListener::bind(&address)?
            }
            bound => bound?,
        };
        std::fs::set_permissions(&address, std::fs::Permissions::from_mode(0o600))?;
        Ok(Some(Listener { listener, address }))
    }

    pub async fn accept(&mut self) -> io::Result<Box<dyn Stream>> {
        Ok(Box::new(self.listener.accept().await?.0))
    }
}

#[cfg(unix)]
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.address);
    }
}

#[cfg(windows)]
pub struct Listener {
    next: tokio::net::windows::named_pipe::NamedPipeServer,
    address: String,
}

#[cfg(windows)]
impl Listener {
    /// `None` when another service has this library.
    pub async fn bind(library_directory: &Path) -> io::Result<Option<Self>> {
        use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};

        let address = address(library_directory);
        let next = match ServerOptions::new()
            .first_pipe_instance(true)
            .create(&address)
        {
            // Another service has it. One whose instances are all taken answers as busy.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                const ERROR_PIPE_BUSY: i32 = 231;
                return match ClientOptions::new().open(&address) {
                    Ok(_) => Ok(None),
                    Err(busy) if busy.raw_os_error() == Some(ERROR_PIPE_BUSY) => Ok(None),
                    Err(_) => Err(error),
                };
            }
            created => created?,
        };
        Ok(Some(Listener { next, address }))
    }

    pub async fn accept(&mut self) -> io::Result<Box<dyn Stream>> {
        self.next.connect().await?;
        // The next instance exists before this client is served, so none finds no pipe.
        let next = tokio::net::windows::named_pipe::ServerOptions::new().create(&self.address)?;
        Ok(Box::new(std::mem::replace(&mut self.next, next)))
    }
}
