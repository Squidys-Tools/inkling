//! The pictures of the cards on screen, decoded off the render thread by Rune's image cache.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use inkling_protocol::{ItemKind, LibraryCard};
use rune::{Image, ImageCache, ImageLimits, Pixels, SurfaceFit, Waker};

/// Device pixels per point that a picture is decoded at.
const SCALE: f32 = 2.0;

/// Sample photographs & artworks bundled for the demo library so headless screenshots
/// and the browser WASM demo render real images without filesystem I/O.
const SAMPLE_PICTURES: &[(&str, &[u8])] = &[
    (
        "samples/kiyomizu.webp",
        include_bytes!("../../../../apps/site/src/media/things/kiyomizu.webp"),
    ),
    (
        "samples/arashiyama.webp",
        include_bytes!("../../../../apps/site/src/media/things/arashiyama.webp"),
    ),
    (
        "samples/great-wave.webp",
        include_bytes!("../../../../apps/site/src/media/things/great-wave.webp"),
    ),
    (
        "samples/earthrise.webp",
        include_bytes!("../../../../apps/site/src/media/things/earthrise.webp"),
    ),
    (
        "samples/sudden-shower.webp",
        include_bytes!("../../../../apps/site/src/media/things/sudden-shower.webp"),
    ),
    (
        "samples/aurora-iss.webp",
        include_bytes!("../../../../apps/site/src/media/things/aurora-iss.webp"),
    ),
    (
        "samples/wheat-field.webp",
        include_bytes!("../../../../apps/site/src/media/things/wheat-field.webp"),
    ),
    (
        "assets/items/demo-post-1/avatar.webp",
        include_bytes!("../../../../apps/site/src/media/things/pale-blue-dot.webp"),
    ),
    (
        "assets/items/demo-post-1/card.webp",
        include_bytes!("../../../../apps/site/src/media/things/wheat-field.webp"),
    ),
];

fn embedded_sample_bytes(path: &str) -> Option<&'static [u8]> {
    SAMPLE_PICTURES
        .iter()
        .find_map(|(key, bytes)| (*key == path).then_some(*bytes))
}

/// Extracts bundled sample picture paths referenced as `](samples/...)` in Markdown.
#[must_use]
pub(crate) fn embedded_markdown_images(markdown: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut rest = markdown;
    while let Some(start) = rest.find("](samples/") {
        let after = &rest[start + 2..];
        let Some(end) = after.find(')') else {
            break;
        };
        let path = &after[..end];
        if embedded_sample_bytes(path).is_some() && !paths.iter().any(|p| p == path) {
            paths.push(path.to_owned());
        }
        rest = &after[end + 1..];
    }
    paths
}

/// The most room a picture inside an article is given, in points.
const ARTICLE_BOX: [f32; 2] = [920.0, 920.0];

/// The path, inside the library, of the picture that stands for `card`.
#[must_use]
pub fn picture_path(card: &LibraryCard) -> Option<&str> {
    card.thumbnail_path.as_deref().or_else(|| {
        // A new picture has no thumbnail until the background job has drawn one.
        (ItemKind::parse_or_default(&card.kind) == ItemKind::Image)
            .then_some(card.local_asset_path.as_deref())
            .flatten()
    })
}

/// Holds a decoded picture only while something shows it, so a large library does not fill
/// memory.
#[derive(Default)]
pub struct Pictures {
    root: Option<PathBuf>,
    cache: Option<ImageCache>,
    shown: HashMap<String, Image>,
    opened: Option<Opened>,
    /// The pictures inside the article being read.
    held: HashMap<String, Image>,
}

/// The one picture being looked at on its own.
struct Opened {
    path: String,
    full: Image,
    /// Stands in when the original cannot be read.
    thumbnail: Option<Image>,
    /// The view has been told the picture is ready to draw.
    drawn: bool,
}

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pictures")
            .field("shown", &self.shown.len())
            .finish_non_exhaustive()
    }
}

impl Pictures {
    /// Sets the library folder that picture paths are inside.
    pub fn set_library(&mut self, root: PathBuf) {
        self.root = Some(root);
    }

    /// Where a path inside the library is on disk.
    #[must_use]
    pub fn file(&self, relative: &str) -> Option<PathBuf> {
        if embedded_sample_bytes(relative).is_some() || super::pdf::is_embedded_sample_pdf(relative)
        {
            return None;
        }
        self.root.as_ref().map(|root| root.join(relative))
    }

    /// Starts loading; `waker` redraws the window when a picture is ready.
    pub fn start(&mut self, waker: Waker) {
        let limits = ImageLimits::new()
            .with_gpu_only(true)
            .with_first_frame_only(true);
        self.cache = Some(ImageCache::new(waker).with_default_limits(limits));
    }

    /// Synchronously decodes all bundled sample images so single-frame headless captures
    /// (`--snap`) draw crisp demo photography on the first frame.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn preload_samples(&mut self) {
        if self.cache.is_none() {
            self.start(Arc::new(|| {}));
        }
        let Some(cache) = &self.cache else {
            return;
        };
        for &(path, bytes) in SAMPLE_PICTURES {
            let image = self.shown.entry(path.to_owned()).or_insert_with(|| {
                cache.load_resized(
                    Arc::<[u8]>::from(bytes),
                    [640.0, 640.0],
                    SCALE,
                    SurfaceFit::Fit,
                )
            });
            let _ = image.wait();
        }
    }

    /// Loads the picture at `path`, to be drawn in a box of `size` points.
    pub fn show(&mut self, path: &str, size: [f32; 2]) {
        let Some(cache) = &self.cache else {
            return;
        };
        if let Some(bytes) = embedded_sample_bytes(path) {
            if self.shown.contains_key(path) {
                return;
            }
            let image = cache.load_resized(Arc::<[u8]>::from(bytes), size, SCALE, SurfaceFit::Fill);
            self.shown.insert(path.to_owned(), image);
            return;
        }
        let Some(root) = &self.root else {
            return;
        };
        let image = cache.file_resized(root.join(path), size, SCALE, SurfaceFit::Fill);
        self.shown.insert(path.to_owned(), image);
    }

    /// Lets go of a picture that has left the screen.
    pub fn hide(&mut self, path: &str) {
        if embedded_sample_bytes(path).is_some() {
            return;
        }
        self.shown.remove(path);
    }

    /// Loads the pictures at `paths` for the article being read, and lets go of the others.
    pub fn hold(&mut self, paths: &[String]) {
        self.held.retain(|path, _| paths.contains(path));
        let Some(cache) = &self.cache else {
            return;
        };
        for path in paths {
            if self.held.contains_key(path) {
                continue;
            }
            if let Some(bytes) = embedded_sample_bytes(path) {
                let image = cache.load_resized(
                    Arc::<[u8]>::from(bytes),
                    ARTICLE_BOX,
                    SCALE,
                    SurfaceFit::Fit,
                );
                #[cfg(not(target_arch = "wasm32"))]
                let _ = image.wait();
                self.held.insert(path.clone(), image);
            } else if let Some(root) = &self.root {
                self.held.insert(
                    path.clone(),
                    cache.file_resized(root.join(path), ARTICLE_BOX, SCALE, SurfaceFit::Fit),
                );
            }
        }
    }

    /// The article's pictures by path, decoded or still decoding.
    #[must_use]
    pub fn held(&self) -> HashMap<String, Image> {
        self.held.clone()
    }

    /// Loads the picture at `path` at its own size, to look at it closely, with `thumbnail`
    /// to fall back on.
    pub fn open(&mut self, path: &str, thumbnail: Option<&str>) {
        let Some(full) = self.load(path) else {
            return;
        };
        let thumbnail = thumbnail
            .filter(|thumbnail| *thumbnail != path)
            .and_then(|thumbnail| self.load(thumbnail));
        self.opened = Some(Opened {
            path: path.to_owned(),
            full,
            thumbnail,
            drawn: false,
        });
    }

    /// True once, when the opened picture has been decoded. The view draws it at its own
    /// shape, so it has to be built again then and not only painted again.
    pub fn poll(&mut self) -> bool {
        let Some(opened) = &self.opened else {
            return false;
        };
        if opened.drawn || self.opened(&opened.path).is_none() {
            return false;
        }
        if let Some(opened) = &mut self.opened {
            opened.drawn = true;
        }
        true
    }

    /// Lets go of the picture opened from `path`.
    pub fn close(&mut self, path: &str) {
        if self.opened.as_ref().is_some_and(|o| o.path == path) {
            self.opened = None;
        }
    }

    /// The picture opened from `path` and its size in pixels, once it has been decoded.
    #[must_use]
    pub fn opened(&self, path: &str) -> Option<(Pixels, [f32; 2])> {
        let opened = self.opened.as_ref().filter(|o| o.path == path)?;
        let image = if opened.full.error().is_some() {
            opened.thumbnail.as_ref()?
        } else {
            &opened.full
        };
        let [width, height] = image.size()?;
        #[allow(
            clippy::cast_precision_loss,
            reason = "picture sides are far below 2^23"
        )]
        let size = [width as f32, height as f32];
        Some((image.pixels().clone(), size))
    }

    fn load(&self, path: &str) -> Option<Image> {
        let cache = self.cache.as_ref()?;
        if let Some(bytes) = embedded_sample_bytes(path) {
            let image = cache.load(Arc::<[u8]>::from(bytes));
            // Bundled samples are small and already in memory, and a snapshot draws once.
            #[cfg(not(target_arch = "wasm32"))]
            let _ = image.wait();
            return Some(image);
        }
        // The size only matters to vector files; other pictures keep their own.
        Some(cache.file(self.root.as_ref()?.join(path), 1024.0, 1.0))
    }

    /// The whole picture at `path`, at its own size, to copy it. Decodes off the
    /// render thread, so ask a little before it is wanted.
    #[must_use]
    pub fn whole(&self, path: &str) -> Option<Image> {
        let (Some(root), Some(cache)) = (&self.root, &self.cache) else {
            return None;
        };
        let limits = ImageLimits::new().with_first_frame_only(true);
        Some(cache.file_with_limits(root.join(path), 4096.0, 1.0, limits))
    }

    /// The picture at `path`, unless it is not on screen or could not be read.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<Pixels> {
        let image = self.shown.get(path)?;
        image.error().is_none().then(|| image.pixels().clone())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    /// A 1×1 PNG.
    const DOT: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    #[test]
    fn a_picture_is_held_while_it_is_shown() {
        let dir = std::env::temp_dir().join(format!("inkling-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tempdir");
        std::fs::write(dir.join("dot.png"), DOT).expect("file");
        let mut pictures = Pictures::default();
        pictures.set_library(dir.clone());
        pictures.start(Arc::new(|| {}));

        pictures.show("dot.png", [10.0, 10.0]);
        pictures.show("gone.png", [10.0, 10.0]);
        assert_eq!(pictures.shown["dot.png"].wait(), Ok([1, 1]));
        let _ = pictures.shown["gone.png"].wait();
        assert!(pictures.get("dot.png").is_some());
        assert!(pictures.get("gone.png").is_none());

        pictures.hide("dot.png");
        assert!(pictures.get("dot.png").is_none());

        pictures.open("gone.png", Some("dot.png"));
        let opened = pictures.opened.as_ref().expect("opened");
        let _ = opened.full.wait();
        let _ = opened.thumbnail.as_ref().expect("thumbnail").wait();
        assert!(pictures.poll());
        assert!(!pictures.poll());
        assert_eq!(
            pictures.opened("gone.png").map(|(_, size)| size),
            Some([1.0, 1.0])
        );
        pictures.close("dot.png");
        assert!(pictures.opened("gone.png").is_some());
        pictures.close("gone.png");
        assert!(pictures.opened("gone.png").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn embedded_sample_pictures_decode_without_library_root() {
        let mut pictures = Pictures::default();
        pictures.preload_samples();
        for &(path, _) in SAMPLE_PICTURES {
            assert!(
                pictures.get(path).is_some(),
                "expected bundled sample image {path} to decode"
            );
        }
    }
}
