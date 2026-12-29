//! The pages of the open PDF and their thumbnails, drawn one at a time on a thread of
//! their own.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use inkling_protocol::{ItemKind, LibraryCard};
use rune::{Pixels, Waker};

/// Pixels across that a page is drawn at, enough for the widest it shows on a dense screen.
const DRAWN_WIDTH: u32 = 1520;
/// Zoomed in, a page is drawn finer, up to this: past it each page costs too much memory.
const MAX_DRAWN_WIDTH: u32 = 3040;
/// Pixels across a thumbnail is drawn at.
const THUMB_DRAWN_WIDTH: u32 = 128;
/// The zoom a PDF opens at, in percent of the width that fits, and how far it goes.
const FIT: u16 = 100;
const MIN_ZOOM: u16 = 50;
const MAX_ZOOM: u16 = 300;
const ZOOM_STEP: u16 = 25;

/// A picture of page `index`: the page itself, or its thumbnail.
type Drawing = (usize, bool);

#[cfg_attr(
    target_arch = "wasm32",
    allow(dead_code, reason = "the browser demo draws no pages")
)]
struct Ask {
    drawing: Drawing,
    width: u32,
}

/// What the thread sends back.
#[cfg_attr(
    target_arch = "wasm32",
    allow(dead_code, reason = "the browser demo draws no pages")
)]
enum Reply {
    Sizes(Vec<[f32; 2]>),
    Page {
        drawing: Drawing,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    Unreadable,
}

/// The saved file behind a PDF's card, inside the library.
#[must_use]
pub fn pdf_path(card: &LibraryCard) -> Option<&str> {
    (ItemKind::parse_or_default(&card.kind) == ItemKind::Pdf)
        .then_some(card.local_asset_path.as_deref())
        .flatten()
}

#[derive(Default)]
pub struct PdfReader {
    waker: Option<Waker>,
    open: Option<Open>,
    /// How wide the pages have room to be, in points.
    pub width: f32,
}

struct Open {
    path: String,
    sizes: Vec<[f32; 2]>,
    unreadable: bool,
    zoom: u16,
    drawn: HashMap<Drawing, Pixels>,
    /// What is on screen; the thread skips what has gone before its turn.
    wanted: Arc<Mutex<HashSet<Drawing>>>,
    asks: mpsc::Sender<Ask>,
    replies: mpsc::Receiver<Reply>,
}

impl std::fmt::Debug for PdfReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdfReader")
            .field("open", &self.open.as_ref().map(|open| &open.path))
            .finish_non_exhaustive()
    }
}

impl PdfReader {
    /// `waker` redraws the window when a page is ready.
    pub fn start(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Starts reading `file`, known to the view as `path`.
    pub fn open(&mut self, path: &str, file: PathBuf) {
        if self.open.as_ref().is_some_and(|open| open.path == path) {
            return;
        }
        let (asks, asked) = mpsc::channel();
        let (answer, replies) = mpsc::channel();
        let wanted = Arc::default();
        spawn(file, asked, Arc::clone(&wanted), answer, self.waker.clone());
        self.open = Some(Open {
            path: path.to_owned(),
            sizes: Vec::new(),
            unreadable: false,
            zoom: FIT,
            drawn: HashMap::new(),
            wanted,
            asks,
            replies,
        });
    }

    /// Lets go of the PDF known as `path`, which also ends its thread.
    pub fn close(&mut self, path: &str) {
        if self.of(path).is_some() {
            self.open = None;
        }
    }

    /// Takes in what the thread has drawn. `true` when there is something new to show.
    pub fn poll(&mut self) -> bool {
        let Some(open) = &mut self.open else {
            return false;
        };
        let mut changed = false;
        while let Ok(reply) = open.replies.try_recv() {
            changed = true;
            match reply {
                Reply::Sizes(sizes) => open.sizes = sizes,
                Reply::Page {
                    drawing,
                    width,
                    height,
                    rgba,
                } => {
                    if lock(&open.wanted).contains(&drawing) {
                        open.drawn
                            .insert(drawing, Pixels::from_rgba(width, height, rgba));
                    }
                }
                Reply::Unreadable => open.unreadable = true,
            }
        }
        changed
    }

    /// The size of every page of the PDF at `path`, empty until it has been read.
    #[must_use]
    pub fn sizes(&self, path: &str) -> &[[f32; 2]] {
        self.of(path).map_or(&[], |open| &open.sizes)
    }

    /// Whether the file at `path` turned out not to be a PDF that can be drawn.
    #[must_use]
    pub fn unreadable(&self, path: &str) -> bool {
        self.of(path).is_some_and(|open| open.unreadable)
    }

    /// Page `index`, or its thumbnail, came on screen.
    pub fn want(&mut self, path: &str, index: usize, thumb: bool) {
        if let Some(open) = self.of(path)
            && lock(&open.wanted).insert((index, thumb))
        {
            open.ask((index, thumb));
        }
    }

    /// Page `index`, or its thumbnail, left the screen.
    pub fn leave(&mut self, path: &str, index: usize, thumb: bool) {
        if let Some(open) = &mut self.open
            && open.path == path
        {
            lock(&open.wanted).remove(&(index, thumb));
            open.drawn.remove(&(index, thumb));
        }
    }

    #[must_use]
    pub fn page(&self, path: &str, index: usize) -> Option<&Pixels> {
        self.of(path)?.drawn.get(&(index, false))
    }

    #[must_use]
    pub fn thumbnail(&self, path: &str, index: usize) -> Option<&Pixels> {
        self.of(path)?.drawn.get(&(index, true))
    }

    /// The first page on screen, counted from 0.
    #[must_use]
    pub fn current(&self, path: &str) -> usize {
        self.of(path).map_or(0, |open| {
            lock(&open.wanted)
                .iter()
                .filter(|(_, thumb)| !thumb)
                .map(|(index, _)| *index)
                .min()
                .unwrap_or(0)
        })
    }

    /// The zoom in percent of the width that fits.
    #[must_use]
    pub fn zoom(&self) -> u16 {
        self.open.as_ref().map_or(FIT, |open| open.zoom)
    }

    /// Zooms the open PDF a step in or out, or back to fitting with 0. `false` with none
    /// open.
    pub fn zoom_by(&mut self, steps: i8) -> bool {
        let Some(open) = &mut self.open else {
            return false;
        };
        let zoom = match steps {
            0 => FIT,
            1.. => open.zoom.saturating_add(ZOOM_STEP).min(MAX_ZOOM),
            _ => open.zoom.saturating_sub(ZOOM_STEP).max(MIN_ZOOM),
        };
        if zoom != open.zoom {
            let before = drawn_width(open.zoom);
            open.zoom = zoom;
            // Pages on screen are drawn again; what they show now stays until then.
            if drawn_width(zoom) != before {
                let showing: Vec<Drawing> = lock(&open.wanted)
                    .iter()
                    .filter(|(_, thumb)| !thumb)
                    .copied()
                    .collect();
                for drawing in showing {
                    open.ask(drawing);
                }
            }
        }
        true
    }

    fn of(&self, path: &str) -> Option<&Open> {
        self.open.as_ref().filter(|open| open.path == path)
    }
}

impl Open {
    fn ask(&self, drawing: Drawing) {
        let width = if drawing.1 {
            THUMB_DRAWN_WIDTH
        } else {
            drawn_width(self.zoom)
        };
        // The thread only stops listening when the file was unreadable.
        let _ = self.asks.send(Ask { drawing, width });
    }
}

fn drawn_width(zoom: u16) -> u32 {
    (DRAWN_WIDTH * u32::from(zoom) / u32::from(FIT)).clamp(DRAWN_WIDTH, MAX_DRAWN_WIDTH)
}

fn lock(wanted: &Mutex<HashSet<Drawing>>) -> std::sync::MutexGuard<'_, HashSet<Drawing>> {
    wanted.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn(
    file: PathBuf,
    asked: mpsc::Receiver<Ask>,
    wanted: Arc<Mutex<HashSet<Drawing>>>,
    answer: mpsc::Sender<Reply>,
    waker: Option<Waker>,
) {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let say = move |reply| {
        let heard = answer.send(reply).is_ok();
        if let Some(waker) = &waker {
            waker();
        }
        heard
    };
    let failed = say.clone();
    let draw = move || {
        let read = || {
            // Longer files are refused before they are read into memory.
            let length = std::fs::metadata(&file).ok()?.len();
            (length <= inkling_pdf::MAX_PDF_BYTES as u64).then_some(())?;
            inkling_pdf::Pages::open(std::fs::read(&file).ok()?)
        };
        let Some(pdf) = catch_unwind(read).ok().flatten() else {
            say(Reply::Unreadable);
            return;
        };
        let mut sizes = pdf.sizes();
        sizes.truncate(inkling_pdf::MAX_PDF_PAGES);
        say(Reply::Sizes(sizes));
        for Ask { drawing, width } in asked {
            if !lock(&wanted).contains(&drawing) {
                continue;
            }
            // A page that cannot be drawn stays blank.
            let drawn = catch_unwind(AssertUnwindSafe(|| pdf.draw(drawing.0, width)));
            if let Ok(Some(page)) = drawn
                && !say(Reply::Page {
                    drawing,
                    width: page.width,
                    height: page.height,
                    rgba: page.rgba,
                })
            {
                return;
            }
        }
    };
    if std::thread::Builder::new()
        .name("pdf-pages".to_owned())
        .spawn(draw)
        .is_err()
    {
        failed(Reply::Unreadable);
    }
}

/// The browser demo has no files to read.
#[cfg(target_arch = "wasm32")]
fn spawn(
    _: PathBuf,
    _: mpsc::Receiver<Ask>,
    _: Arc<Mutex<HashSet<Drawing>>>,
    answer: mpsc::Sender<Reply>,
    _: Option<Waker>,
) {
    let _ = answer.send(Reply::Unreadable);
}
