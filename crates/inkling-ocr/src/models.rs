//! The pinned `ocrs` model files.

use crate::{OcrError, PrepareFuture};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;
use tokio::io::AsyncWriteExt as _;

pub(crate) const DIRECTORY: &str = "ocrs-df0edd17";
const BASE: &str =
    "https://huggingface.co/robertknight/ocrs/resolve/df0edd170279ab971b53e094c627255a87e1a503";

struct ModelFile {
    name: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const DETECTION: ModelFile = ModelFile {
    name: "text-detection-ssfbcj81.rten",
    bytes: 2_523_564,
    sha256: "614aafabf27c94d386f7aa036c967c2e47e4b9938fa11531ca8f5698c1ca4c36",
};
const RECOGNITION: ModelFile = ModelFile {
    name: "text-rec-checkpoint-s52qdbqt.rten",
    bytes: 9_716_444,
    sha256: "606d9a0414c6b73c99df75b707c11c70d1c8b12e1d4f900922e185fc37bfca65",
};

fn unavailable(error: impl std::fmt::Display) -> OcrError {
    OcrError::Unavailable(error.to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Downloads whichever model files are missing.
pub(crate) fn fetch(directory: &Path) -> PrepareFuture<'_> {
    Box::pin(async move {
        for file in [DETECTION, RECOGNITION] {
            let target = directory.join(file.name);
            if !target.is_file() {
                download(&file, &target).await?;
            }
        }
        Ok(())
    })
}

/// Writes beside the target and renames, so a partial download is never loaded.
async fn download(file: &ModelFile, target: &Path) -> Result<(), OcrError> {
    let directory = target
        .parent()
        .ok_or_else(|| unavailable("no model directory"))?;
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(unavailable)?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(unavailable)?;
    let mut response = client
        .get(format!("{BASE}/{}", file.name))
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(unavailable)?;

    let partial = target.with_extension("partial");
    let mut out = tokio::fs::File::create(&partial)
        .await
        .map_err(unavailable)?;
    let mut hash = Sha256::new();
    let mut written = 0_u64;
    while let Some(chunk) = response.chunk().await.map_err(unavailable)? {
        written += chunk.len() as u64;
        if written > file.bytes {
            break;
        }
        hash.update(&chunk);
        out.write_all(&chunk).await.map_err(unavailable)?;
    }
    out.flush().await.map_err(unavailable)?;
    drop(out);
    if written != file.bytes || hex(&hash.finalize()) != file.sha256 {
        let _ = tokio::fs::remove_file(&partial).await;
        return Err(unavailable(format!(
            "{} did not match its published hash",
            file.name
        )));
    }
    tokio::fs::rename(&partial, target)
        .await
        .map_err(unavailable)
}

/// Reads one model file, removing one that does not match so it is fetched again.
fn verified(directory: &Path, file: &ModelFile) -> Result<rten::Model, OcrError> {
    let path = directory.join(file.name);
    let bytes = std::fs::read(&path).map_err(unavailable)?;
    if hex(&Sha256::digest(&bytes)) != file.sha256 {
        let _ = std::fs::remove_file(&path);
        return Err(unavailable(format!(
            "{} was damaged and has been removed",
            file.name
        )));
    }
    rten::Model::load(bytes).map_err(unavailable)
}

pub(crate) fn load(directory: &Path) -> Result<ocrs::OcrEngine, OcrError> {
    ocrs::OcrEngine::new(ocrs::OcrEngineParams {
        detection_model: Some(verified(directory, &DETECTION)?),
        recognition_model: Some(verified(directory, &RECOGNITION)?),
        ..Default::default()
    })
    .map_err(unavailable)
}
