//! Where the service listens, matching `apps/desktop/src/service/address.ts`: a socket in
//! the library folder or, on Windows, a named pipe named from it.

use crate::database::Library;
use crate::wire::{self, Identity};
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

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

async fn client<S>(mut stream: S, library: Rc<Library>, identity: Rc<Identity>)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    // The app's own calls to the service ("host") are not ported yet.
    if let Ok(Some(role)) = wire::accept(&mut stream, &identity).await {
        // However one ends, the connection is finished.
        let _ = match role.as_str() {
            "library" => crate::rpc::serve(stream, library).await,
            "worker" => crate::worker::serve(stream, &library.worker).await,
            _ => Ok(()),
        };
    }
}

/// Listens for as long as the service runs. `holds` runs once the address is this service's, and
/// so the library is too: another service that has it is left alone.
#[cfg(unix)]
pub async fn serve(
    library_directory: &Path,
    library: Rc<Library>,
    identity: Rc<Identity>,
    holds: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use tokio::net::{UnixListener, UnixStream};

    // A Unix socket's path has to fit in `sockaddr_un`: 104 bytes on macOS, 108 on Linux.
    const MAX_SOCKET_PATH_BYTES: usize = 100;
    let mut address = library_directory.join("service.sock");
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
        address = folder.join(format!("{}.sock", library_id(library_directory)));
    }
    let listener = match UnixListener::bind(&address) {
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
            // Another service has this library, or a socket was left by one that crashed.
            if UnixStream::connect(&address).await.is_ok() {
                return Ok(());
            }
            std::fs::remove_file(&address)?;
            UnixListener::bind(&address)?
        }
        bound => bound?,
    };
    std::fs::set_permissions(&address, std::fs::Permissions::from_mode(0o600))?;
    holds()?;
    loop {
        let (stream, _) = listener.accept().await?;
        tokio::task::spawn_local(client(stream, library.clone(), identity.clone()));
    }
}

#[cfg(windows)]
pub async fn serve(
    library_directory: &Path,
    library: Rc<Library>,
    identity: Rc<Identity>,
    holds: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    use tokio::net::windows::named_pipe::{ClientOptions, ServerOptions};

    let address = format!(r"\\.\pipe\inkling-{}", library_id(library_directory));
    let mut next = match ServerOptions::new()
        .first_pipe_instance(true)
        .create(&address)
    {
        // Another service has this library. One whose instances are all taken answers as busy.
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            const ERROR_PIPE_BUSY: i32 = 231;
            return match ClientOptions::new().open(&address) {
                Ok(_) => Ok(()),
                Err(busy) if busy.raw_os_error() == Some(ERROR_PIPE_BUSY) => Ok(()),
                Err(_) => Err(error),
            };
        }
        created => created?,
    };
    holds()?;
    loop {
        next.connect().await?;
        let connected = next;
        // The next instance exists before this client is served, so none finds no pipe.
        next = ServerOptions::new().create(&address)?;
        tokio::task::spawn_local(client(connected, library.clone(), identity.clone()));
    }
}
