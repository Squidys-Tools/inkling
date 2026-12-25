//! What a text or a picture means to the search models, as `packages/jobs/src/embeddings.ts`
//! makes it: the same model files, run by the same ONNX Runtime library, which ships beside the
//! app. Each model runs in a process of its own, which gives its memory back when it leaves.

use crate::database::Library;
use crate::lanes::give_memory_back;
use crate::log;
use crate::reader::{self, hear, say, Reader};
use crate::search::{IMAGE_MODEL, TEXT_MODEL};
use crate::text::trim;
use crate::thumbnail;
use crate::worker::Stopped;
use base64::prelude::{Engine, BASE64_STANDARD};
use ort::ep::CPU;
use ort::inputs;
use ort::session::Session;
use ort::value::Tensor;
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tokenizers::{EncodeOptions, Tokenizer};
use tokio::sync::Mutex;

pub const RUN_MODEL: &str = "--run-model";

/// Which files the models are, and where they come from.
const FILES: &str = include_str!("../../../packages/jobs/src/model-manifest.json");
const DIMENSION: usize = 768;
/// The attention over a longer text takes gigabytes.
const MOST_TOKENS: usize = 2048;
/// About 65,000 tokens. A whole book would hold up everything else for hours.
const MOST_WINDOWS: usize = 32;
const STACK: usize = 8 * 1024 * 1024;

/// After this long without work a model's process is closed. The one for searches stays for as
/// long as an app is open.
const IDLE: Duration = Duration::from_secs(30);
const IDLE_CHECK: Duration = Duration::from_secs(10);

/// Where the models and what runs them are.
#[derive(Clone, Default)]
pub struct Places {
    /// The ONNX Runtime library. Without it, the worker runs the models.
    pub runtime: Option<PathBuf>,
    pub cache: Option<PathBuf>,
    pub bundled: Option<PathBuf>,
}

#[derive(Default)]
struct Lane {
    /// Held through each answer, since a process runs one text or picture at a time.
    process: Mutex<Option<Reader>>,
    used: Cell<Option<Instant>>,
}

#[derive(Default)]
pub struct Models {
    places: Places,
    /// Apart from the searches', which cannot wait the minute that a long text takes.
    documents: Lane,
    searches: Lane,
    pictures: Lane,
    /// Set when the models cannot run here, and the worker has to run them.
    given_up: Cell<bool>,
}

enum Failure {
    /// This computer cannot run the models from here.
    CannotRun(String),
    Failed(String),
}

impl Models {
    pub fn new(places: Places) -> Self {
        Self {
            places,
            ..Self::default()
        }
    }

    pub fn are_here(&self) -> bool {
        self.places.runtime.is_some() && self.places.cache.is_some() && !self.given_up.get()
    }

    /// Asks a lane's process, starting it if need be, or gives `None` when the worker has to
    /// answer instead.
    async fn ask(
        &self,
        lane: &Lane,
        name: &str,
        may_download: bool,
        request: Value,
    ) -> Result<Option<Value>, Stopped> {
        if !self.are_here() {
            return Ok(None);
        }
        let mut process = lane.process.lock().await;
        // Whoever stops waiting takes the process along: it would answer the next with this.
        let mut running = match process.take() {
            Some(running) => running,
            None => match self.start(name, may_download).await {
                Ok(started) => started,
                Err(Failure::Failed(reason)) => return Err(reason.into()),
                Err(Failure::CannotRun(reason)) => {
                    if !self.given_up.replace(true) {
                        log::failed(
                            "the models cannot run here, so the worker runs them",
                            &reason,
                        );
                    }
                    return Ok(None);
                }
            },
        };
        lane.used.set(Some(Instant::now()));
        running.say(&request).await?;
        let mut answer = running.hear().await?;
        lane.used.set(Some(Instant::now()));
        *process = Some(running);
        match answer["reason"].take() {
            Value::String(reason) => Err(reason.into()),
            _ => Ok(Some(answer)),
        }
    }

    async fn start(&self, name: &str, may_download: bool) -> Result<Reader, Failure> {
        let files: Value = serde_json::from_str(FILES).unwrap_or_default();
        let mut arguments: Vec<OsString> = vec![RUN_MODEL.into()];
        arguments.extend(self.places.runtime.iter().map(OsString::from));
        for part in ["model", "tokenizer"] {
            if files[name][part].is_object() {
                let folder = files[name]["name"].as_str().unwrap_or_default();
                let found = self.file(folder, &files[name][part], may_download).await;
                arguments.push(found.map_err(Failure::Failed)?.into());
            }
        }
        let arguments: Vec<_> = arguments.iter().map(OsString::as_os_str).collect();
        let mut process = Reader::start(&arguments).map_err(Failure::CannotRun)?;
        let began = process.hear().await.map_err(Failure::CannotRun)?;
        match began["reason"].as_str() {
            Some(reason) => Err(Failure::CannotRun(reason.to_string())),
            None => Ok(process),
        }
    }

    /// One of a model's files, from the first place that has it whole.
    async fn file(
        &self,
        folder: &str,
        file: &Value,
        may_download: bool,
    ) -> Result<PathBuf, String> {
        let field = |name: &str| file[name].as_str().unwrap_or_default().to_string();
        let inside = Path::new(folder).join(field("path"));
        let digest = field("sha256");
        let kept = self.places.cache.iter().chain(&self.places.bundled);
        for place in kept.map(|place| place.join(&inside)) {
            let (path, digest) = (place.clone(), digest.clone());
            let is_whole = tokio::task::spawn_blocking(move || is_file(&path, &digest));
            if is_whole.await.unwrap_or(false) {
                return Ok(place);
            }
        }
        let cache = self.places.cache.as_ref();
        let target = cache
            .filter(|_| may_download)
            .map(|cache| cache.join(inside));
        let target = target.ok_or("the models are not here yet")?;
        let began = Instant::now();
        let fetched = download(&field("url"), &target, &digest).await;
        match &fetched {
            Ok(()) => log::info(
                "model downloaded",
                json!({ "took": began.elapsed().as_millis() as u64 }),
            ),
            Err(error) => log::failed("a model could not be downloaded", error),
        }
        fetched.map(|()| target)
    }

    /// Loads the model that searches use, so the first does not wait for it.
    pub async fn warm(&self) {
        let _ = self.query("warm up").await;
    }

    pub async fn query(&self, text: &str) -> Result<Option<Value>, Stopped> {
        if !self.are_here() {
            return Ok(None);
        }
        let request = text_request("search_query", text)?;
        let answer = self.ask(&self.searches, "text", false, request).await?;
        Ok(answer.map(|answer| {
            let numbers = numbers(&answer).into_iter().map(f64::from);
            numbers.collect()
        }))
    }

    pub async fn document(&self, text: &str) -> Result<Option<Value>, Stopped> {
        if !self.are_here() {
            return Ok(None);
        }
        let request = text_request("search_document", text)?;
        let answer = self.ask(&self.documents, "text", true, request).await?;
        Ok(answer.map(|answer| embedding(answer, TEXT_MODEL)))
    }

    /// A picture's embedding, or `None` when the worker has to make it.
    pub async fn picture(&self, file: &Value) -> Result<Option<Value>, Stopped> {
        let answer = self.ask(&self.pictures, "image", true, file.clone());
        match answer.await? {
            Some(answer) if !answer["bytes"].is_string() => Err(Stopped::unreadable()),
            answer => Ok(answer.map(|answer| embedding(answer, IMAGE_MODEL))),
        }
    }

    fn close_idle(&self, is_app_open: bool) {
        for lane in [&self.documents, &self.searches, &self.pictures] {
            let is_kept = is_app_open && std::ptr::eq(lane, &self.searches);
            let is_idle = lane.used.get().is_some_and(|used| used.elapsed() >= IDLE);
            if is_idle && !is_kept {
                if let Ok(mut process) = lane.process.try_lock() {
                    process.take();
                }
            }
        }
    }
}

pub async fn close_when_idle(library: Rc<Library>) {
    loop {
        tokio::time::sleep(IDLE_CHECK).await;
        library.models.close_idle(library.app.is_connected());
    }
}

fn text_request(purpose: &str, text: &str) -> Result<Value, Stopped> {
    static SAYS_SOMETHING: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]").expect("a valid pattern"));
    let text = trim(text);
    if !SAYS_SOMETHING.is_match(text) {
        return Err(Stopped::Failed {
            reason: "text contains no embeddable characters".to_string(),
            permanent: true,
        });
    }
    Ok(json!({ "text": format!("{purpose}: {text}") }))
}

fn embedding(mut answer: Value, model: &str) -> Value {
    json!({ "model": model, "bytes": answer["bytes"].take(), "dimension": DIMENSION })
}

fn numbers(answer: &Value) -> Vec<f32> {
    let bytes = answer["bytes"].as_str().unwrap_or_default();
    let bytes = BASE64_STANDARD.decode(bytes).unwrap_or_default();
    let number = |bytes: &[u8; 4]| f32::from_le_bytes(*bytes);
    bytes.as_chunks().0.iter().map(number).collect()
}

fn is_file(path: &Path, digest: &str) -> bool {
    let hashed = std::fs::File::open(path).and_then(|mut file| {
        let (mut hash, mut part) = (Sha256::new(), vec![0; 1 << 20]);
        loop {
            match file.read(&mut part)? {
                0 => return Ok(hash.finalize()),
                length => hash.update(&part[..length]),
            }
        }
    });
    hashed.is_ok_and(|hash| is_digest(&hash, digest))
}

fn is_digest(hash: &[u8], digest: &str) -> bool {
    let written: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    written == digest
}

/// The bytes land beside the target and move into place once they have proved whole, so a
/// download that was cut off never passes for a model.
async fn download(url: &str, target: &Path, digest: &str) -> Result<(), String> {
    let folder = target.parent().ok_or("a model has no folder")?;
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let mut name = target.as_os_str().to_owned();
    name.push(format!(".{}.part", std::process::id()));
    let partial = PathBuf::from(name);
    let fetched = async {
        let client = reqwest::Client::builder()
            .no_proxy()
            .read_timeout(Duration::from_secs(60))
            .build()
            .map_err(|error| error.to_string())?;
        let answer = client.get(url).send().await;
        let mut answer = answer
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| error.to_string())?;
        let mut file = std::fs::File::create(&partial).map_err(|error| error.to_string())?;
        let mut hash = Sha256::new();
        while let Some(chunk) = answer.chunk().await.map_err(|error| error.to_string())? {
            hash.update(&chunk);
            file.write_all(&chunk).map_err(|error| error.to_string())?;
        }
        if !is_digest(&hash.finalize(), digest) {
            return Err("a model came with other bytes than expected".to_string());
        }
        drop(file);
        std::fs::rename(&partial, target).map_err(|error| error.to_string())
    };
    let fetched = fetched.await;
    if fetched.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    fetched
}

/// The process's own side: a model, and the tokenizer that a text needs first.
pub fn run_here(arguments: Vec<OsString>) -> ExitCode {
    reader::run(STACK, move || {
        let loaded = match arguments.as_slice() {
            [runtime, model] => load(runtime, model, 2).map(|session| (session, None)),
            [runtime, model, tokenizer] => tokenizers::from_file(tokenizer)
                .map_err(|error| error.to_string())
                .and_then(|tokenizer| Ok((load(runtime, model, 4)?, Some(tokenizer)))),
            _ => return None,
        };
        let (mut session, tokenizer) = match loaded {
            Ok(loaded) => loaded,
            Err(reason) => return say(&json!({ "reason": reason })),
        };
        give_memory_back();
        say(&json!({}))?;
        while let Some(request) = hear() {
            let made = match &tokenizer {
                Some(tokenizer) => {
                    let text = request["text"].as_str()?;
                    of_text(&mut session, tokenizer, text).map(Some)
                }
                None => match read_picture(&request) {
                    Some(pixels) => of_picture(&mut session, pixels).map(Some),
                    None => Ok(None),
                },
            };
            say(&match made {
                Ok(Some(vector)) => {
                    let bytes: Vec<u8> =
                        vector.iter().flat_map(|part| part.to_le_bytes()).collect();
                    json!({ "bytes": BASE64_STANDARD.encode(bytes) })
                }
                Ok(None) => json!({}),
                Err(error) => json!({ "reason": error.to_string() }),
            })?;
        }
        Some(())
    })
}

fn load(runtime: &OsString, model: &OsString, threads: usize) -> Result<Session, String> {
    // An arena would keep what the longest text took.
    let processor = CPU::default().with_arena_allocator(false).build();
    let environment = ort::init_from(runtime).map_err(|error| error.to_string())?;
    let environment = environment.build().map_err(|error| error.to_string())?;
    Session::builder(&environment)
        .map_err(|error| error.to_string())?
        // More take no less time, and starve everything else.
        .with_intra_threads(threads)
        .map_err(|error| error.to_string())?
        .with_execution_providers([processor])
        .map_err(|error| error.to_string())?
        .commit_from_file(model)
        .map_err(|error| error.to_string())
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

fn of_text(session: &mut Session, tokenizer: &Tokenizer, text: &str) -> Result<Vec<f32>, String> {
    let encoded = tokenizer.encode(text, &EncodeOptions::default()).wait();
    let encoded = encoded.map_err(|error| error.to_string())?;
    let encoded = encoded.first().ok_or("the text has no tokens")?;
    let tokens: Vec<i64> = encoded.ids().iter().map(|&id| id.into()).collect();
    let mut sum = vec![0_f32; DIMENSION];
    let mut count = 0;
    for window in windows(&tokens) {
        let length = window.len();
        let row = |values: Vec<i64>| Tensor::from_array(([1, length], values));
        let made = (|| {
            let output = session.run(inputs![
                "input_ids" => row(window)?,
                "token_type_ids" => row(vec![0; length])?,
                "attention_mask" => row(vec![1; length])?,
            ])?;
            let (_, states) = output["last_hidden_state"].try_extract_tensor::<f32>()?;
            for state in states.as_chunks::<DIMENSION>().0 {
                for (sum, value) in sum.iter_mut().zip(state) {
                    *sum += value;
                }
            }
            Ok::<_, ort::Error>(states.len())
        })();
        let made = made.map_err(|error| error.to_string())?;
        if made != length * DIMENSION {
            return Err("the text model answered in another shape".to_string());
        }
        count += length;
    }
    for value in &mut sum {
        *value /= count as f32;
    }
    center(&mut sum);
    to_unit_length(&mut sum);
    Ok(sum)
}

fn read_picture(request: &Value) -> Option<Vec<f32>> {
    const EDGE: u32 = 224;
    const MEAN: [f64; 3] = [0.4814547, 0.4578275, 0.4082107];
    const SPREAD: [f64; 3] = [0.26862954, 0.2613026, 0.2757771];
    let bytes = std::fs::read(request["path"].as_str()?).ok()?;
    let square = thumbnail::square(&bytes, EDGE)?;
    let plane = |channel: usize| {
        square.pixels().map(move |pixel| {
            let value = f64::from(pixel.0[channel]) / 255.0;
            ((value - MEAN[channel]) / SPREAD[channel]) as f32
        })
    };
    Some((0..3).flat_map(plane).collect())
}

fn of_picture(session: &mut Session, pixels: Vec<f32>) -> Result<Vec<f32>, String> {
    let made = (|| {
        let input = Tensor::from_array(([1_usize, 3, 224, 224], pixels))?;
        let output = session.run(inputs!["pixel_values" => input])?;
        let (_, states) = output["last_hidden_state"].try_extract_tensor::<f32>()?;
        // The first state stands for the whole picture.
        Ok::<_, ort::Error>(states.iter().take(DIMENSION).copied().collect::<Vec<_>>())
    })();
    let mut vector = made.map_err(|error| error.to_string())?;
    if vector.len() != DIMENSION {
        return Err("the image model answered in another shape".to_string());
    }
    to_unit_length(&mut vector);
    Ok(vector)
}

// These two round as `embeddings.ts` does, so both make the same bytes.

fn center(vector: &mut [f32]) {
    let count = vector.len() as f32;
    let mean = vector.iter().sum::<f32>() / count;
    let squares: f32 = vector.iter().map(|value| (value - mean).powi(2)).sum();
    let variance = squares / count;
    let scale = ((f64::from(variance) + 1e-12) as f32).sqrt();
    for value in vector {
        *value = ((f64::from(*value) - f64::from(mean)) / f64::from(scale)) as f32;
    }
}

fn to_unit_length(vector: &mut [f32]) {
    let length = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if length > f32::EPSILON {
        for value in vector {
            *value /= length;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_read_in_windows() {
        let text = |body: usize| {
            let body = (0..body as i64).map(|token| token + 1000);
            [101]
                .into_iter()
                .chain(body)
                .chain([102])
                .collect::<Vec<_>>()
        };
        assert_eq!(windows(&text(MOST_TOKENS - 2)).len(), 1);
        let two = windows(&text(MOST_TOKENS - 1));
        assert_eq!(two.len(), 2);
        assert_eq!(two[1], [101, 1000 + MOST_TOKENS as i64 - 2, 102]);
        assert_eq!(windows(&text(MOST_TOKENS * 40)).len(), MOST_WINDOWS);
    }

    #[tokio::test]
    async fn a_download_is_kept_only_when_whole() {
        let folder = std::env::temp_dir().join(format!("inkling-model-{}", std::process::id()));
        let target = folder.join("onnx/model.onnx");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            for body in ["other", "model"] {
                let (mut socket, _) = listener.accept().unwrap();
                let _ = socket.read(&mut [0; 4096]).unwrap();
                write!(socket, "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n{body}").unwrap();
            }
        });
        let digest = "9372c470eeadd5ecd9c3c74c2b3cb633f8e2f2fad799250a0f70d652b6b825e4";
        assert!(download(&url, &target, digest).await.is_err());
        let left = std::fs::read_dir(target.parent().unwrap()).unwrap();
        assert_eq!(left.count(), 0);
        download(&url, &target, digest).await.unwrap();
        assert!(is_file(&target, digest));
        served.join().unwrap();
        std::fs::remove_dir_all(folder).unwrap();
    }
}
