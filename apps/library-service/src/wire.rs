//! Frames and the handshake, matching `packages/rpc-electron/src/socket-port.ts` and
//! `apps/desktop/src/service/handshake.ts`: a length (four bytes, little endian) and that
//! much JSON, and both ends proving they hold the library's token without sending it.

use crate::text::read_json;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{json, Value};
use sha2::Sha256;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// All a peer that has proved nothing yet needs to say.
const MAX_HANDSHAKE_BYTES: u32 = 64 * 1024;
/// A 50 MB capture is the largest thing that crosses; this only refuses nonsense.
pub const MAX_FRAME_BYTES: u32 = 256 * 1024 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

pub struct Identity {
    pub token: String,
    pub build: String,
    pub pid: u32,
    /// Set for a self-hosted library, which no app may take over.
    pub is_served: bool,
}

pub async fn read_frame(input: &mut (impl AsyncRead + Unpin), limit: u32) -> io::Result<Value> {
    let length = input.read_u32_le().await?;
    if length > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut body = vec![0; length as usize];
    input.read_exact(&mut body).await?;
    Ok(read_json(&body)?)
}

pub async fn write_frame(
    output: &mut (impl AsyncWrite + Unpin),
    message: &Value,
) -> io::Result<()> {
    let mut frame = vec![0; 4];
    serde_json::to_writer(&mut frame, message)?;
    let length = u32::try_from(frame.len() - 4)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "frame too large"))?;
    frame[..4].copy_from_slice(&length.to_le_bytes());
    output.write_all(&frame).await?;
    output.flush().await
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

fn random_hex() -> io::Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(hex(&bytes))
}

fn mac(token: &str, side: &str, first: &str, second: &str) -> Hmac<Sha256> {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(token.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(format!("{side}:{first}:{second}").as_bytes());
    mac
}

fn proves(message: &Value, expected: &Hmac<Sha256>) -> bool {
    let proof = message["proof"].as_str().and_then(unhex);
    proof.is_some_and(|proof| expected.clone().verify_slice(&proof).is_ok())
}

/// The role the peer asked for once both ends have proved the token, or `None`.
pub async fn accept<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    identity: &Identity,
) -> io::Result<Option<String>> {
    tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let hello = read_frame(stream, MAX_HANDSHAKE_BYTES).await?;
        let (Some(role), Some(theirs)) = (hello["role"].as_str(), hello["nonce"].as_str()) else {
            return Ok(None);
        };
        let ours = random_hex()?;
        let proof = hex(&mac(&identity.token, "service", theirs, &ours)
            .finalize()
            .into_bytes());
        write_frame(
            stream,
            &json!({ "nonce": ours, "proof": proof, "build": identity.build, "pid": identity.pid }),
        )
        .await?;
        let answer = read_frame(stream, MAX_HANDSHAKE_BYTES).await?;
        if !proves(&answer, &mac(&identity.token, "app", &ours, theirs)) {
            return Ok(None);
        }
        if identity.is_served && role == "host" {
            write_frame(stream, &json!({ "welcome": false, "selfHosted": true })).await?;
            return Ok(None);
        }
        write_frame(stream, &json!({ "welcome": true })).await?;
        Ok(Some(role.to_string()))
    })
    .await
    .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

/// Proves the token to a service, and asks for `role`. The other end of `accept`, for the
/// `inkling` command.
#[allow(dead_code)]
pub async fn greet<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    token: &str,
    role: &str,
) -> io::Result<()> {
    tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let refused = |why: &str| Err(io::Error::new(io::ErrorKind::PermissionDenied, why));
        let ours = random_hex()?;
        write_frame(stream, &json!({ "role": role, "nonce": ours })).await?;
        let challenge = read_frame(stream, MAX_HANDSHAKE_BYTES).await?;
        let theirs = challenge["nonce"].as_str().unwrap_or_default();
        if !proves(&challenge, &mac(token, "service", &ours, theirs)) {
            return refused("what answered is not this library's service");
        }
        let proof = hex(&mac(token, "app", theirs, &ours).finalize().into_bytes());
        write_frame(stream, &json!({ "proof": proof })).await?;
        if read_frame(stream, MAX_HANDSHAKE_BYTES).await?["welcome"] != true {
            return refused("the service refused the connection");
        }
        Ok(())
    })
    .await
    .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

fn valid_token(text: String) -> Option<String> {
    let token = text.trim();
    (token.len() == 64
        && token
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
    .then(|| token.to_string())
}

/// The token beside the database, written by whichever process asks for it first.
pub fn service_token(library_directory: &Path) -> io::Result<String> {
    let path = library_directory.join("service.token");
    let read = || std::fs::read_to_string(&path).ok().and_then(valid_token);
    if let Some(token) = read() {
        return Ok(token);
    }
    let token = random_hex()?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    match options.open(&path) {
        Ok(mut file) => file.write_all(token.as_bytes()).map(|()| token),
        // Another launch wrote it first; or what is there is damaged and is replaced.
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => match read() {
            Some(theirs) => Ok(theirs),
            None => std::fs::write(&path, &token).map(|()| token),
        },
        Err(error) => Err(error),
    }
}
