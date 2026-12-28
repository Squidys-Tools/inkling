//! Length-prefixed JSON framing and mutual HMAC-SHA256 handshake for local
//! Unix domain socket and Windows named pipe RPC links.

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;
use std::io;
use std::time::Duration;
use subtle::ConstantTimeEq;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Upper bound for unauthenticated handshake frames (64 KiB).
pub const MAX_HANDSHAKE_BYTES: u32 = 64 * 1024;

/// Upper bound for authenticated RPC frames (256 MiB for large file captures).
pub const MAX_FRAME_BYTES: u32 = 256 * 1024 * 1024;

/// Maximum time allowed for mutual authentication to complete.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

type HmacSha256 = Hmac<Sha256>;

/// Wire framing and authentication error.
#[derive(Debug, Error)]
pub enum WireError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("json codec error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("frame exceeds maximum size ({size} > {limit})")]
    FrameTooLarge { size: u32, limit: u32 },
    #[error("handshake timed out")]
    Timeout,
    #[error("peer authentication failed")]
    Unauthorized,
    #[error("random generator failed")]
    Entropy,
}

/// Role announced by a client during the handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PeerRole {
    App,
    Client,
    Agent,
}

/// Server identity proven during mutual handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerIdentity {
    pub token: String,
    pub build: String,
    pub pid: u32,
    pub served: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct ServerHello {
    challenge: String,
    build: String,
    pid: u32,
    served: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct ClientAuth {
    role: PeerRole,
    proof: String,
    challenge: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ServerAuth {
    proof: String,
}

/// Reads a single length-prefixed JSON frame bounded by `limit`.
pub async fn read_frame<T: DeserializeOwned>(
    input: &mut (impl AsyncRead + Unpin),
    limit: u32,
) -> Result<T, WireError> {
    let size = input.read_u32_le().await?;
    if size > limit {
        return Err(WireError::FrameTooLarge { size, limit });
    }
    let mut body = vec![0u8; size as usize];
    input.read_exact(&mut body).await?;
    Ok(serde_json::from_slice(&body)?)
}

/// Writes a single length-prefixed JSON frame.
pub async fn write_frame<T: Serialize + Sync>(
    output: &mut (impl AsyncWrite + Unpin),
    message: &T,
) -> Result<(), WireError> {
    const INITIAL_FRAME_CAPACITY: usize = 256;
    let mut frame = Vec::with_capacity(INITIAL_FRAME_CAPACITY);
    frame.extend_from_slice(&[0u8; 4]);
    serde_json::to_writer(&mut frame, message)?;
    let body_len = frame.len() - 4;
    let size = u32::try_from(body_len).map_err(|_| WireError::FrameTooLarge {
        size: u32::MAX,
        limit: MAX_FRAME_BYTES,
    })?;
    if size > MAX_FRAME_BYTES {
        return Err(WireError::FrameTooLarge {
            size,
            limit: MAX_FRAME_BYTES,
        });
    }
    frame[..4].copy_from_slice(&size.to_le_bytes());
    output.write_all(&frame).await?;
    output.flush().await?;
    Ok(())
}

/// Constant-time secret equality check backed by `subtle`.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    !a.is_empty() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

fn random_challenge_hex() -> Result<String, WireError> {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).map_err(|_| WireError::Entropy)?;
    Ok(encode_hex(&buf))
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(char::from(HEX_LOWER[usize::from(byte >> 4)]));
        out.push(char::from(HEX_LOWER[usize::from(byte & 0x0f)]));
    }
    out
}

fn hmac_proof(token: &str, domain: &str, challenge: &str) -> String {
    let mut mac = HmacSha256::new_from_slice(token.as_bytes())
        .expect("HMAC-SHA256 accepts keys of any length");
    mac.update(domain.as_bytes());
    mac.update(b":");
    mac.update(challenge.as_bytes());
    encode_hex(&mac.finalize().into_bytes())
}

/// Server side of the mutual HMAC-SHA256 handshake.
pub async fn accept_handshake<S>(
    stream: &mut S,
    identity: &ServerIdentity,
) -> Result<PeerRole, WireError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let challenge = random_challenge_hex()?;
        write_frame(
            stream,
            &ServerHello {
                challenge: challenge.clone(),
                build: identity.build.clone(),
                pid: identity.pid,
                served: identity.served,
            },
        )
        .await?;

        let client: ClientAuth = read_frame(stream, MAX_HANDSHAKE_BYTES).await?;
        let expected_client = hmac_proof(&identity.token, "client", &challenge);
        if !constant_time_eq(&client.proof, &expected_client) {
            return Err(WireError::Unauthorized);
        }

        let server_proof = hmac_proof(&identity.token, "server", &client.challenge);
        write_frame(
            stream,
            &ServerAuth {
                proof: server_proof,
            },
        )
        .await?;
        Ok(client.role)
    })
    .await
    .map_err(|_| WireError::Timeout)?
}

/// Client side of the mutual HMAC-SHA256 handshake.
pub async fn initiate_handshake<S>(
    stream: &mut S,
    token: &str,
    role: PeerRole,
) -> Result<(String, u32, bool), WireError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let hello: ServerHello = read_frame(stream, MAX_HANDSHAKE_BYTES).await?;
        let client_challenge = random_challenge_hex()?;
        let proof = hmac_proof(token, "client", &hello.challenge);
        write_frame(
            stream,
            &ClientAuth {
                role,
                proof,
                challenge: client_challenge.clone(),
            },
        )
        .await?;

        let server: ServerAuth = read_frame(stream, MAX_HANDSHAKE_BYTES).await?;
        let expected_server = hmac_proof(token, "server", &client_challenge);
        if !constant_time_eq(&server.proof, &expected_server) {
            return Err(WireError::Unauthorized);
        }
        Ok((hello.build, hello.pid, hello.served))
    })
    .await
    .map_err(|_| WireError::Timeout)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mutual_handshake_succeeds_with_matching_token() {
        let (mut server_io, mut client_io) = tokio::io::duplex(4096);
        let identity = ServerIdentity {
            token: "secret-library-token".to_owned(),
            build: "dev".to_owned(),
            pid: 42,
            served: false,
        };

        let (server_res, client_res) = tokio::join!(
            accept_handshake(&mut server_io, &identity),
            initiate_handshake(&mut client_io, "secret-library-token", PeerRole::App),
        );

        assert_eq!(server_res.expect("server auth"), PeerRole::App);
        let (build, pid, served) = client_res.expect("client auth");
        assert_eq!(build, "dev");
        assert_eq!(pid, 42);
        assert!(!served);
    }

    #[tokio::test]
    async fn mutual_handshake_rejects_wrong_token() {
        let (mut server_io, mut client_io) = tokio::io::duplex(4096);
        let identity = ServerIdentity {
            token: "correct-token".to_owned(),
            build: "dev".to_owned(),
            pid: 99,
            served: false,
        };

        let (server_res, client_res) = tokio::join!(
            async {
                let res = accept_handshake(&mut server_io, &identity).await;
                drop(server_io);
                res
            },
            initiate_handshake(&mut client_io, "wrong-token", PeerRole::Agent),
        );

        assert!(matches!(server_res, Err(WireError::Unauthorized)));
        assert!(client_res.is_err());
    }

    #[tokio::test]
    async fn read_frame_rejects_oversized_length_prefix() {
        let (mut writer, mut reader) = tokio::io::duplex(64);
        writer
            .write_all(&(MAX_HANDSHAKE_BYTES + 1).to_le_bytes())
            .await
            .expect("write");
        let err = read_frame::<serde_json::Value>(&mut reader, MAX_HANDSHAKE_BYTES)
            .await
            .expect_err("must reject oversized frame");
        assert!(matches!(err, WireError::FrameTooLarge { .. }));
    }

    #[test]
    fn encode_hex_lut_matches_lowercase_hex_format() {
        assert_eq!(encode_hex(&[]), "");
        assert_eq!(encode_hex(&[0x00, 0x09, 0x0a, 0x5f, 0xff]), "00090a5fff");
    }
}
