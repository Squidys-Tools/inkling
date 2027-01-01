//! The pinned `PaddleOCR` model files.

use crate::{OcrError, PrepareFuture};
use ort::ep::CPU;
use ort::session::Session;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;
use tokio::io::AsyncWriteExt as _;

pub(super) const DIRECTORY: &str = "ppocr-v5-latin";

struct ModelFile {
    name: &'static str,
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const FINDER: ModelFile = ModelFile {
    name: "det.onnx",
    url: "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det_onnx/resolve/e6f4fa85f00e168c862bc462aebca69eef9b3d3d/inference.onnx",
    bytes: 4_826_518,
    sha256: "a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d",
};
const READER: ModelFile = ModelFile {
    name: "latin-rec.onnx",
    url: "https://huggingface.co/PaddlePaddle/latin_PP-OCRv5_mobile_rec_onnx/resolve/89d3a50e2c27e2e7cceeab0e944c25c807d5db4f/inference.onnx",
    bytes: 8_042_023,
    sha256: "7888113072263cb471b93f66dd5e2ad70548dc526fa1ace760d0d973dd121498",
};

/// The characters the reader knows, in the order of its classes. It is the
/// `character_dict` published with [`READER`] (`PaddleOCR`, Apache-2.0), so the
/// two change together.
pub(super) fn alphabet() -> Vec<&'static str> {
    include_str!("latin.dict").lines().collect()
}

pub(super) struct Models {
    pub(super) finder: Session,
    pub(super) reader: Session,
}

/// Reading runs beside search and the app, so it does not take every core.
const THREADS: usize = 4;

fn unavailable(error: impl std::fmt::Display) -> OcrError {
    OcrError::Unavailable(error.to_string())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Downloads whichever model files are missing.
pub(super) fn fetch(directory: &Path) -> PrepareFuture<'_> {
    Box::pin(async move {
        for file in [FINDER, READER] {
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

    let mut partial_name = target.as_os_str().to_owned();
    partial_name.push(format!(".{}.partial", std::process::id()));
    let partial = std::path::PathBuf::from(partial_name);

    let outcome = async {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .build()
            .map_err(unavailable)?;
        let mut response = client
            .get(file.url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|err| unavailable(err.without_url()))?;

        let mut out = tokio::fs::File::create(&partial)
            .await
            .map_err(unavailable)?;
        let mut hash = Sha256::new();
        let mut written = 0_u64;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|err| unavailable(err.without_url()))?
        {
            written = written.saturating_add(chunk.len() as u64);
            if written > file.bytes {
                break;
            }
            hash.update(&chunk);
            out.write_all(&chunk).await.map_err(unavailable)?;
        }
        out.flush().await.map_err(unavailable)?;
        drop(out);
        if written != file.bytes || hex(&hash.finalize()) != file.sha256 {
            return Err(unavailable(format!(
                "{} did not match its published hash",
                file.name
            )));
        }
        tokio::fs::rename(&partial, target)
            .await
            .map_err(unavailable)
    }
    .await;

    if outcome.is_err() {
        let _ = tokio::fs::remove_file(&partial).await;
    }
    outcome
}

/// Reads one model file, removing one that does not match so it is fetched again.
fn verified(directory: &Path, file: &ModelFile) -> Result<Session, OcrError> {
    let path = directory.join(file.name);
    let bytes = std::fs::read(&path).map_err(unavailable)?;
    if hex(&Sha256::digest(&bytes)) != file.sha256 {
        let _ = std::fs::remove_file(&path);
        return Err(unavailable(format!(
            "{} was damaged and has been removed",
            file.name
        )));
    }
    let environment = inkling_ai::onnx_environment().map_err(unavailable)?;
    // An arena would keep the memory that the largest picture took.
    let processor = CPU::default().with_arena_allocator(false).build();
    Session::builder(&environment)
        .map_err(unavailable)?
        .with_intra_threads(THREADS)
        .map_err(unavailable)?
        .with_execution_providers([processor])
        .map_err(unavailable)?
        .commit_from_memory(&bytes)
        .map_err(unavailable)
}

pub(super) fn load(directory: &Path) -> Result<Models, OcrError> {
    Ok(Models {
        finder: verified(directory, &FINDER)?,
        reader: verified(directory, &READER)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alphabet_has_one_entry_for_each_of_the_readers_classes() {
        // The reader answers 838 classes: these, "nothing" and a space.
        let alphabet = alphabet();
        assert_eq!(alphabet.len(), 836);
        assert!(["a", "é", "£", "€"].iter().all(|c| alphabet.contains(c)));
    }
}
