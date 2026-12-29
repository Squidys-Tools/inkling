//! Nomic Embed Text v1.5, run on this computer by ONNX Runtime.
//!
//! The model files are pinned by revision and SHA-256 and downloaded once into
//! the library's `models/` directory. Nothing here touches the network except
//! [`Embedder::prepare`].

use crate::{AiError, Embedder, PrepareFuture, l2_normalize_in_place};
use ort::ep::CPU;
use ort::session::Session;
use ort::value::Tensor;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tokenizers::{EncodeOptions, Tokenizer};
use tokio::io::AsyncWriteExt as _;

/// Stored with every vector, so vectors from another model are never compared.
pub const TEXT_MODEL: &str = "nomic-embed-text-v1.5";
pub const TEXT_DIMENSION: usize = 768;
/// How alike a text and a query have to be before the text counts as a match.
const MATCH_FLOOR: f32 = 0.55;
/// Attention over a longer text takes gigabytes.
const MOST_TOKENS: usize = 2048;
/// About 65,000 tokens. A whole book would hold up everything behind it for hours.
const MOST_WINDOWS: usize = 32;
/// More text than the windows can hold, so a huge body is not tokenized in full.
const MOST_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct ModelFile {
    pub(crate) name: &'static str,
    pub(crate) url: String,
    pub(crate) sha256: String,
}

fn published_files() -> [ModelFile; 2] {
    const BASE: &str = "https://huggingface.co/nomic-ai/nomic-embed-text-v1.5/resolve/e9b6763023c676ca8431644204f50c2b100d9aab";
    [
        ModelFile {
            name: "model_int8.onnx",
            url: format!("{BASE}/onnx/model_int8.onnx"),
            sha256: "b4342336debaea79de872370664b0aaeb67dea4605513d00ee236ea871a81f27".to_owned(),
        },
        ModelFile {
            name: "tokenizer.json",
            url: format!("{BASE}/tokenizer.json"),
            sha256: "d241a60d5e8f04cc1b2b3e9ef7a4921b27bf526d9f6050ab90f9267a1f9e5c66".to_owned(),
        },
    ]
}

struct Model {
    session: Session,
    tokenizer: Tokenizer,
}

/// The on-device text embedding model.
///
/// Searches and documents have a session each, so a search never waits behind a
/// long document.
pub struct NomicEmbedder {
    directory: PathBuf,
    files: [ModelFile; 2],
    verified: AtomicBool,
    queries: Mutex<Option<Model>>,
    documents: Mutex<Option<Model>>,
}

impl std::fmt::Debug for NomicEmbedder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NomicEmbedder")
            .field("directory", &self.directory)
            .finish_non_exhaustive()
    }
}

impl NomicEmbedder {
    /// `models_directory` is the library's `models/` directory. Creating this reads nothing.
    #[must_use]
    pub fn new(models_directory: &Path) -> Self {
        Self {
            directory: models_directory.join(TEXT_MODEL),
            files: published_files(),
            verified: AtomicBool::new(false),
            queries: Mutex::new(None),
            documents: Mutex::new(None),
        }
    }

    /// Checks the files against their pinned hashes once, removing one that does
    /// not match so that the next [`Embedder::prepare`] downloads it again.
    fn verify(&self) -> Result<(), AiError> {
        if self.verified.load(Ordering::Acquire) {
            return Ok(());
        }
        for file in &self.files {
            let path = self.directory.join(file.name);
            let digest = hash_file(&path).map_err(unavailable)?;
            if digest != file.sha256 {
                let _ = std::fs::remove_file(&path);
                return Err(AiError::ModelUnavailable(format!(
                    "{} was damaged and has been removed",
                    file.name
                )));
            }
        }
        self.verified.store(true, Ordering::Release);
        Ok(())
    }

    fn load(&self, threads: usize) -> Result<Model, AiError> {
        self.verify()?;
        let [model, tokenizer] = &self.files;
        let tokenizer =
            tokenizers::from_file(self.directory.join(tokenizer.name)).map_err(unavailable)?;
        let environment = onnx_environment()?;
        // An arena would keep the memory that the longest text took.
        let processor = CPU::default().with_arena_allocator(false).build();
        let session = Session::builder(&environment)
            .map_err(unavailable)?
            .with_intra_threads(threads)
            .map_err(unavailable)?
            .with_execution_providers([processor])
            .map_err(unavailable)?
            .commit_from_file(self.directory.join(model.name))
            .map_err(unavailable)?;
        Ok(Model { session, tokenizer })
    }

    fn run(
        &self,
        lane: &Mutex<Option<Model>>,
        threads: usize,
        prefix: &str,
        text: &str,
    ) -> Result<Vec<f32>, AiError> {
        let text = text.trim();
        let text = &text[..text.floor_char_boundary(MOST_BYTES)];
        let prompt = format!("{prefix}: {text}");
        // A panic mid-inference leaves a session that can still be used.
        let mut lane = lane.lock().unwrap_or_else(PoisonError::into_inner);
        if lane.is_none() {
            *lane = Some(self.load(threads)?);
        }
        let Some(model) = lane.as_mut() else {
            return Err(AiError::ModelUnavailable("not loaded".to_owned()));
        };
        let result = embed_windows(model, &prompt);
        drop(lane);
        result
    }
}

impl Embedder for NomicEmbedder {
    fn model_id(&self) -> &'static str {
        TEXT_MODEL
    }

    fn dimensions(&self) -> usize {
        TEXT_DIMENSION
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>, AiError> {
        self.run(&self.documents, 2, "search_document", text)
    }

    fn picture_model(&self) -> Option<&str> {
        Some(crate::PICTURE_MODEL)
    }

    fn embed_query(&self, text: &str) -> Result<Vec<f32>, AiError> {
        self.run(&self.queries, 4, "search_query", text)
    }

    fn similarity_floor(&self) -> f32 {
        MATCH_FLOOR
    }

    fn is_ready(&self) -> bool {
        self.files
            .iter()
            .all(|file| self.directory.join(file.name).is_file())
    }

    fn prepare(&self) -> PrepareFuture<'_> {
        Box::pin(async move {
            for file in &self.files {
                let target = self.directory.join(file.name);
                if !target.is_file() {
                    download(file, &target).await?;
                }
            }
            Ok(())
        })
    }

    fn release(&self) {
        self.documents
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

/// ONNX Runtime allows one environment in a process, for the life of the process,
/// so everything that runs a model shares this one.
///
/// # Errors
/// Returns [`AiError::ModelUnavailable`] when ONNX Runtime cannot start.
pub fn onnx_environment() -> Result<ort::environment::Environment, AiError> {
    static ENVIRONMENT: Mutex<Option<ort::environment::Environment>> = Mutex::new(None);
    let mut environment = ENVIRONMENT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(existing) = environment.as_ref() {
        let cloned = existing.clone();
        drop(environment);
        return Ok(cloned);
    }
    let built = ort::init().build().map_err(unavailable)?;
    *environment = Some(built.clone());
    drop(environment);
    Ok(built)
}

fn unavailable(error: impl std::fmt::Display) -> AiError {
    AiError::ModelUnavailable(error.to_string())
}

fn inference(error: impl std::fmt::Display) -> AiError {
    AiError::Inference(error.to_string())
}

/// A long text in parts that each keep the tokens that begin and end it.
fn windows(tokens: &[i64]) -> Vec<Vec<i64>> {
    let [first, body @ .., last] = tokens else {
        return vec![tokens.to_vec()];
    };
    if tokens.len() <= MOST_TOKENS {
        return vec![tokens.to_vec()];
    }
    body.chunks(MOST_TOKENS - 2)
        .take(MOST_WINDOWS)
        .map(|part| [&[*first], part, &[*last]].concat())
        .collect()
}

/// The mean of every token's state across all windows, layer-normalized and then
/// scaled to unit length, as the model's authors pool it.
fn embed_windows(model: &mut Model, text: &str) -> Result<Vec<f32>, AiError> {
    let encoded = model
        .tokenizer
        .encode(text, &EncodeOptions::default())
        .wait()
        .map_err(inference)?;
    let encoded = encoded
        .first()
        .ok_or_else(|| AiError::Inference("the text has no tokens".to_owned()))?;
    let tokens: Vec<i64> = encoded.ids().iter().map(|&id| id.into()).collect();

    let mut sum = vec![0.0_f32; TEXT_DIMENSION];
    let mut count = 0_usize;
    for window in windows(&tokens) {
        let length = window.len();
        let row = |values: Vec<i64>| Tensor::from_array(([1, length], values));
        let output = model
            .session
            .run(ort::inputs![
                "input_ids" => row(window).map_err(inference)?,
                "token_type_ids" => row(vec![0; length]).map_err(inference)?,
                "attention_mask" => row(vec![1; length]).map_err(inference)?,
            ])
            .map_err(inference)?;
        let (_, states) = output["last_hidden_state"]
            .try_extract_tensor::<f32>()
            .map_err(inference)?;
        if states.len() != length * TEXT_DIMENSION {
            return Err(AiError::DimensionMismatch {
                expected: length * TEXT_DIMENSION,
                actual: states.len(),
            });
        }
        for state in states.as_chunks::<TEXT_DIMENSION>().0 {
            for (sum, value) in sum.iter_mut().zip(state) {
                *sum += value;
            }
        }
        count += length;
    }

    if count == 0 {
        return Err(AiError::Inference("the text has no tokens".to_owned()));
    }
    #[allow(clippy::cast_precision_loss)]
    let count = count as f32;
    for value in &mut sum {
        *value /= count;
    }
    layer_normalize(&mut sum);
    l2_normalize_in_place(&mut sum);
    Ok(sum)
}

fn layer_normalize(vector: &mut [f32]) {
    #[allow(clippy::cast_precision_loss)]
    let count = vector.len() as f32;
    let mean = vector.iter().sum::<f32>() / count;
    let variance = vector
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f32>()
        / count;
    let scale = (variance + 1e-12).sqrt();
    for value in vector {
        *value = (*value - mean) / scale;
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut part = vec![0; 1 << 20];
    loop {
        match file.read(&mut part)? {
            0 => return Ok(hex(&hash.finalize())),
            length => hash.update(&part[..length]),
        }
    }
}

/// The bytes land beside the target and move into place once they have proved
/// whole, so a download that was cut off never passes for a model.
pub(crate) async fn download(file: &ModelFile, target: &Path) -> Result<(), AiError> {
    let failed = |error: String| AiError::Download(format!("{}: {error}", file.name));
    if let Some(folder) = target.parent() {
        tokio::fs::create_dir_all(folder)
            .await
            .map_err(|error| failed(error.to_string()))?;
    }
    let mut name = target.as_os_str().to_owned();
    name.push(format!(".{}.part", std::process::id()));
    let partial = PathBuf::from(name);

    let fetched = async {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60))
            .build()
            .map_err(|error| error.to_string())?;
        let mut response = client
            .get(&file.url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| error.without_url().to_string())?;
        let mut out = tokio::fs::File::create(&partial)
            .await
            .map_err(|error| error.to_string())?;
        let mut hash = Sha256::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| error.without_url().to_string())?
        {
            hash.update(&chunk);
            out.write_all(&chunk)
                .await
                .map_err(|error| error.to_string())?;
        }
        out.flush().await.map_err(|error| error.to_string())?;
        drop(out);
        if hex(&hash.finalize()) != file.sha256 {
            return Err("the bytes are not the ones expected".to_owned());
        }
        tokio::fs::rename(&partial, target)
            .await
            .map_err(|error| error.to_string())
    }
    .await;

    if fetched.is_err() {
        let _ = tokio::fs::remove_file(&partial).await;
    }
    fetched.map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt as _;

    #[test]
    fn a_long_text_is_read_in_windows() {
        let text = |body: usize| {
            let body = (0..body).map(|token| i64::try_from(token).expect("small") + 1000);
            [101]
                .into_iter()
                .chain(body)
                .chain([102])
                .collect::<Vec<_>>()
        };
        assert_eq!(windows(&text(MOST_TOKENS - 2)).len(), 1);
        let two = windows(&text(MOST_TOKENS - 1));
        assert_eq!(two.len(), 2);
        assert_eq!(two[1].len(), 3);
        assert_eq!(windows(&text(MOST_TOKENS * 40)).len(), MOST_WINDOWS);
    }

    #[tokio::test]
    async fn a_download_is_kept_only_when_whole() {
        let folder = tempfile::tempdir().expect("tempdir");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let file = ModelFile {
            name: "model.onnx",
            url: format!("http://{}/", listener.local_addr().expect("address")),
            // sha256("model")
            sha256: "9372c470eeadd5ecd9c3c74c2b3cb633f8e2f2fad799250a0f70d652b6b825e4".to_owned(),
        };
        let served = tokio::spawn(async move {
            for body in ["other", "model"] {
                let (mut socket, _) = listener.accept().await.expect("accept");
                let _ = socket.read(&mut [0; 4096]).await.expect("request");
                let response = format!("HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n{body}");
                socket
                    .write_all(response.as_bytes())
                    .await
                    .expect("response");
            }
        });
        let target = folder.path().join("nomic/model.onnx");
        assert!(download(&file, &target).await.is_err());
        let left = std::fs::read_dir(target.parent().expect("parent")).expect("dir");
        assert_eq!(left.count(), 0);
        download(&file, &target).await.expect("whole download");
        assert_eq!(hash_file(&target).expect("hash"), file.sha256);
        served.await.expect("server");
    }

    #[test]
    fn without_its_files_the_model_reports_unavailable() {
        let folder = tempfile::tempdir().expect("tempdir");
        let embedder = NomicEmbedder::new(folder.path());
        assert!(!embedder.is_ready());
        assert!(matches!(
            embedder.embed_query("anything"),
            Err(AiError::ModelUnavailable(_))
        ));
    }

    /// Runs the published model. `INKLING_MODELS_DIR` names a library `models/`
    /// directory; missing files are downloaded into it.
    #[tokio::test]
    #[ignore = "needs the 137 MB model"]
    async fn the_published_model_matches_by_meaning() {
        let Some(folder) = std::env::var_os("INKLING_MODELS_DIR") else {
            panic!("set INKLING_MODELS_DIR");
        };
        let embedder = NomicEmbedder::new(Path::new(&folder));
        embedder.prepare().await.expect("files");
        let bread = embedder
            .embed("Sourdough starter\nFeed flour and water daily, then bake a crusty loaf.")
            .expect("bread");
        let tax = embedder
            .embed("Tax return\nDeductions for the home office and mileage.")
            .expect("tax");
        let query = embedder.embed_query("baking bread at home").expect("query");
        let score = |other: &[f32]| crate::cosine_similarity(&query, other).expect("same length");
        println!("bread={} tax={}", score(&bread), score(&tax));
        assert!(score(&bread) >= MATCH_FLOOR);
        assert!(score(&tax) < MATCH_FLOOR);
    }
}
