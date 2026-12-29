//! Nomic Embed Vision v1.5, run on this computer by ONNX Runtime.
//!
//! It shares a space with the text model, so pictures that look alike sit close together.
//! The model file is pinned by revision and SHA-256 and downloaded once into the library's
//! `models/` directory. Nothing here touches the network except [`ImageEmbedder::prepare`].

use crate::nomic::{ModelFile, download, hash_file};
use crate::{AiError, PrepareFuture, l2_normalize_in_place, onnx_environment};
use ort::ep::CPU;
use ort::session::Session;
use ort::value::Tensor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// Stored with every vector, so vectors from another model or resize are never compared.
pub const PICTURE_MODEL: &str = "nomic-embed-vision-v1.5-rs";
/// The side of the square of pixels the model looks at.
pub const PICTURE_EDGE: u32 = 224;
const PICTURE_DIMENSION: usize = 768;
const PIXELS: usize = (PICTURE_EDGE * PICTURE_EDGE) as usize;
const MEAN: [f32; 3] = [0.481_454_7, 0.457_827_5, 0.408_210_7];
const STD: [f32; 3] = [0.268_629_54, 0.261_302_6, 0.275_777_1];

/// Turns a picture into a vector. The app runs [`NomicVision`].
pub trait ImageEmbedder: std::fmt::Debug + Send + Sync {
    /// Stored with every vector; vectors are compared only within one model.
    fn model_id(&self) -> &str;

    /// Embed a picture given as a [`PICTURE_EDGE`] square of RGB bytes, row by row, into an
    /// L2-normalized vector. Blocks while it computes.
    ///
    /// # Errors
    /// Returns [`AiError`] if the model is not here or fails.
    fn embed_picture(&self, rgb: &[u8]) -> Result<Vec<f32>, AiError>;

    /// Whether the model's files are on this computer.
    fn is_ready(&self) -> bool {
        true
    }

    /// Fetches what the model still needs. This is the only call that uses the network.
    fn prepare(&self) -> PrepareFuture<'_> {
        Box::pin(async { Ok(()) })
    }

    /// Gives back the memory the model holds, once there are no pictures left.
    fn release(&self) {}
}

/// The on-device picture embedding model.
pub struct NomicVision {
    directory: PathBuf,
    file: ModelFile,
    verified: AtomicBool,
    session: Mutex<Option<Session>>,
}

impl std::fmt::Debug for NomicVision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NomicVision")
            .field("directory", &self.directory)
            .finish_non_exhaustive()
    }
}

impl NomicVision {
    /// `models_directory` is the library's `models/` directory. Creating this reads nothing.
    #[must_use]
    pub fn new(models_directory: &Path) -> Self {
        Self {
            directory: models_directory.join("nomic-embed-vision-v1.5"),
            file: ModelFile {
                name: "model_int8.onnx",
                url: "https://huggingface.co/nomic-ai/nomic-embed-vision-v1.5/resolve/e3a725bce72db07ca4adb1d83da08903f3ee02f8/onnx/model_int8.onnx".to_owned(),
                sha256: "ba9107df6e412828dae8c675096209aa39f6536de8ec8d9a872665b54dc750c3".to_owned(),
            },
            verified: AtomicBool::new(false),
            session: Mutex::new(None),
        }
    }

    /// Checks the file against its pinned hash once, removing one that does not match so
    /// that the next [`ImageEmbedder::prepare`] downloads it again.
    fn load(&self) -> Result<Session, AiError> {
        let unavailable = |error: String| AiError::ModelUnavailable(error);
        let path = self.directory.join(self.file.name);
        if !self.verified.load(Ordering::Acquire) {
            if hash_file(&path).map_err(|error| unavailable(error.to_string()))? != self.file.sha256
            {
                let _ = std::fs::remove_file(&path);
                return Err(unavailable(format!(
                    "{} was damaged and has been removed",
                    self.file.name
                )));
            }
            self.verified.store(true, Ordering::Release);
        }
        let environment = onnx_environment()?;
        // An arena would keep the memory after the last picture.
        let processor = CPU::default().with_arena_allocator(false).build();
        Session::builder(&environment)
            .map_err(|error| unavailable(error.to_string()))?
            .with_intra_threads(2)
            .map_err(|error| unavailable(error.to_string()))?
            .with_execution_providers([processor])
            .map_err(|error| unavailable(error.to_string()))?
            .commit_from_file(&path)
            .map_err(|error| unavailable(error.to_string()))
    }
}

/// The pixels as the model takes them: one plane per colour, around that colour's mean.
fn planes(rgb: &[u8]) -> Result<Vec<f32>, AiError> {
    if rgb.len() != PIXELS * 3 {
        return Err(AiError::DimensionMismatch {
            expected: PIXELS * 3,
            actual: rgb.len(),
        });
    }
    let mut values = Vec::with_capacity(PIXELS * 3);
    for (channel, (mean, std)) in MEAN.into_iter().zip(STD).enumerate() {
        values.extend(
            rgb.iter()
                .skip(channel)
                .step_by(3)
                .map(|&byte| (f32::from(byte) / 255.0 - mean) / std),
        );
    }
    Ok(values)
}

impl ImageEmbedder for NomicVision {
    fn model_id(&self) -> &'static str {
        PICTURE_MODEL
    }

    fn embed_picture(&self, rgb: &[u8]) -> Result<Vec<f32>, AiError> {
        let inference = |error: String| AiError::Inference(error);
        let edge = PICTURE_EDGE as usize;
        let pixels = Tensor::from_array(([1, 3, edge, edge], planes(rgb)?))
            .map_err(|error| inference(error.to_string()))?;
        // A panic mid-inference leaves a session that can still be used.
        let mut session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        if session.is_none() {
            *session = Some(self.load()?);
        }
        let Some(model) = session.as_mut() else {
            return Err(AiError::ModelUnavailable("not loaded".to_owned()));
        };
        let output = model
            .run(ort::inputs!["pixel_values" => pixels])
            .map_err(|error| inference(error.to_string()))?;
        let (_, states) = output["last_hidden_state"]
            .try_extract_tensor::<f32>()
            .map_err(|error| inference(error.to_string()))?;
        // The first state stands for the whole picture.
        let Some(first) = states.get(..PICTURE_DIMENSION) else {
            return Err(AiError::DimensionMismatch {
                expected: PICTURE_DIMENSION,
                actual: states.len(),
            });
        };
        let mut vector = first.to_vec();
        l2_normalize_in_place(&mut vector);
        Ok(vector)
    }

    fn is_ready(&self) -> bool {
        self.directory.join(self.file.name).is_file()
    }

    fn prepare(&self) -> PrepareFuture<'_> {
        Box::pin(async move {
            let target = self.directory.join(self.file.name);
            if !target.is_file() {
                download(&self.file, &target).await?;
            }
            Ok(())
        })
    }

    fn release(&self) {
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_become_one_plane_per_colour() {
        let rgb = [255, 0, 0].repeat(PIXELS);
        let values = planes(&rgb).expect("planes");
        assert!((values[0] - (1.0 - MEAN[0]) / STD[0]).abs() < 1e-6);
        assert!((values[PIXELS] + MEAN[1] / STD[1]).abs() < 1e-6);
        assert!((values[2 * PIXELS] + MEAN[2] / STD[2]).abs() < 1e-6);
        assert!(planes(&rgb[1..]).is_err());
    }

    /// Run by hand with the model in `INKLING_PICTURE_MODELS`: it is too large to fetch in CI.
    #[test]
    #[ignore = "needs the downloaded model"]
    fn the_published_model_tells_colours_apart() {
        let models = std::env::var("INKLING_PICTURE_MODELS").expect("INKLING_PICTURE_MODELS");
        let model = NomicVision::new(Path::new(&models));
        let embed = |colour: [u8; 3]| model.embed_picture(&colour.repeat(PIXELS)).expect("embed");
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
        let (red, crimson, blue) = (
            embed([230, 20, 20]),
            embed([190, 10, 40]),
            embed([20, 40, 220]),
        );
        assert_eq!(red.len(), PICTURE_DIMENSION);
        assert!(near(&red, &crimson) > near(&red, &blue));
    }
}
