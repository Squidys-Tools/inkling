//! Finding items by meaning: what the models make of a query, compared with what they made of
//! each item. Follows `jobs/query-vector.ts`, `jobs/subject-vectors.ts`, `storage/photo-search.ts`
//! and the vector half of `storage/search.ts` in `packages/library/src`.

use crate::cards::{failed, in_order, strings};
use crate::database::Library;
use crate::search::{IMAGE_MODEL, TEXT_MODEL};
use crate::subjects::{self, visual_subjects};
use crate::text::trim;
use rusqlite::params;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;
use tokio::sync::Notify;

/// A busy worker, or one without models yet, must not hold up a search: past this, or on any
/// failure, it ranks by words alone. With no worker it does so at once.
const WAIT: Duration = Duration::from_secs(5);
const MOST_RECENT: usize = 64;
/// How alike a text and a query have to be. A photo and a text score far lower than this however
/// well they match, so photos are judged against other subjects instead.
const FLOOR: f64 = 0.55;
/// Two subjects this close are both allowed, which keeps the dog beside the cat.
const PHOTO_AMBIGUITY: f64 = 0.005;

pub type Vector = Rc<Vec<f64>>;
/// What each label's prompt looks like to the image model, in a fixed order.
pub type Prompts = Vec<(String, Vector)>;

/// What a search has besides its words.
#[derive(Default)]
pub struct Meaning {
    pub query: Option<Vector>,
    /// Set for a Smart Space that collects photos of a subject.
    pub subjects: Option<Rc<Prompts>>,
}

#[derive(Default)]
pub struct Memory {
    /// The newest queries' vectors, oldest first: a model's answer for a text never changes.
    recent: RefCell<Vec<(String, Vector)>>,
    running: RefCell<HashMap<String, Rc<Notify>>>,
    subjects: RefCell<HashMap<String, Vector>>,
    all_subjects: RefCell<Option<Rc<Prompts>>>,
    items: RefCell<Option<Rc<Items>>>,
    /// Goes up with every vector stored.
    pub written: Cell<u64>,
}

impl Memory {
    fn recall(&self, text: &str) -> Option<Vector> {
        let mut recent = self.recent.borrow_mut();
        let at = recent.iter().position(|(known, _)| known == text)?;
        let found = recent.remove(at);
        let vector = found.1.clone();
        recent.push(found);
        Some(vector)
    }

    fn remember(&self, text: String, vector: Vector) {
        let mut recent = self.recent.borrow_mut();
        recent.push((text, vector));
        if recent.len() > MOST_RECENT {
            recent.remove(0);
        }
    }
}

/// Asks the worker for a text's vector, once however many wait for it. It outlives them: a slow
/// first query still loads the model, and is there for the next.
fn embed(library: &Rc<Library>, text: &str) -> Rc<Notify> {
    let memory = &library.memory;
    if let Some(running) = memory.running.borrow().get(text) {
        return running.clone();
    }
    let done = Rc::new(Notify::new());
    memory
        .running
        .borrow_mut()
        .insert(text.to_string(), done.clone());
    let (library, text) = (library.clone(), text.to_string());
    tokio::task::spawn_local({
        let done = done.clone();
        async move {
            let answer = match library.models.query(&text).await {
                Ok(None) => {
                    let request = json!({ "text": text });
                    library.worker.ask("embedQuery", request).await
                }
                Ok(Some(vector)) => Ok(vector),
                Err(error) => Err(error),
            };
            library.memory.running.borrow_mut().remove(&text);
            let vector = answer.ok().and_then(|answer| {
                let numbers = answer.as_array()?.iter().map(Value::as_f64);
                numbers.collect::<Option<Vec<f64>>>()
            });
            if let Some(vector) = vector.filter(|vector| !vector.is_empty()) {
                library.memory.remember(text, Rc::new(vector));
            }
            done.notify_waiters();
        }
    });
    done
}

fn can_embed(library: &Library) -> bool {
    library.models.are_here() || library.worker.is_available()
}

/// Has a query's vector on its way, for the search that will ask for it.
pub fn prefetch(library: &Rc<Library>, text: &str) {
    let text = trim(text);
    if !text.is_empty() && can_embed(library) && library.memory.recall(text).is_none() {
        embed(library, text);
    }
}

pub async fn query_vector(library: &Rc<Library>, text: &str) -> Option<Vector> {
    let text = trim(text);
    if text.is_empty() || !can_embed(library) {
        return None;
    }
    if let Some(known) = library.memory.recall(text) {
        return Some(known);
    }
    let done = embed(library, text);
    tokio::time::timeout(WAIT, done.notified()).await.ok()?;
    library.memory.recall(text)
}

/// Loads the query model as a worker arrives, so the first search does not wait for it. With no
/// app open, the worker is there for one job and needs no more memory than that takes.
pub async fn warm(library: Rc<Library>) {
    loop {
        library.worker.arrived().await;
        let is_waited_for = library.app.is_connected() || !library.worker.is_started_here();
        if is_waited_for && !library.models.are_here() {
            let request = json!({ "text": "warm up" });
            let _ = library.worker.ask("embedQuery", request).await;
        }
        library.worker.left().await;
    }
}

const INTERFACE: &str = "interface";
/// Unlisted subjects that compete with the listed ones, so a fox or a pizza is taken for
/// something else and not for the nearest of them. `otherSubjects` in `visual-subject.ts` says
/// how they were picked.
const OTHERS: [&str; 92] = [
    "person",
    "people",
    "baby",
    "child",
    "face",
    "selfie",
    "wedding",
    "food",
    "meal",
    "dish",
    "drink",
    "bread",
    "salad",
    "sushi",
    "soup",
    "bridge",
    "kitchen",
    "bedroom",
    "parking lot",
    "boat",
    "ship",
    "airplane",
    "helicopter",
    "bus",
    "motorcycle",
    "rocket",
    "lake",
    "waterfall",
    "ocean",
    "sky",
    "cloud",
    "sunset",
    "desert",
    "ice",
    "cave",
    "forest",
    "jungle",
    "bear",
    "lion",
    "tiger",
    "leopard",
    "giraffe",
    "zebra",
    "monkey",
    "gorilla",
    "deer",
    "cow",
    "sheep",
    "goat",
    "rabbit",
    "squirrel",
    "mouse",
    "hamster",
    "bat",
    "fish",
    "shark",
    "whale",
    "dolphin",
    "frog",
    "snake",
    "lizard",
    "insect",
    "butterfly",
    "bee",
    "spider",
    "crab",
    "object",
    "machine",
    "computer",
    "phone",
    "keyboard",
    "book",
    "toy",
    "doll",
    "furniture",
    "chair",
    "table",
    "sofa",
    "bed",
    "lamp",
    "bottle",
    "shoe",
    "bag",
    "clothing",
    "instrument",
    "guitar",
    "chart",
    "diagram",
    "sign",
    "logo",
    "pattern",
    "texture",
];
/// Close to a car and a dog. Search tells them apart; the Smart Spaces were tuned without them.
const SEARCH_ONLY: [&str; 3] = ["truck", "wolf", "tractor"];

fn prompt(label: &str) -> String {
    if label == INTERFACE {
        "a screenshot of a computer screen with text".into()
    } else {
        format!("a photo of a {label}")
    }
}

/// Every one of these labels' vectors, asking for a few at once. `None` unless all are there, or
/// one could win only because its rival was missing. What did arrive is kept for the next time.
async fn vectors_of(library: &Rc<Library>, labels: &[&str]) -> Option<Prompts> {
    let known = &library.memory.subjects;
    let missing: Vec<&str> = labels
        .iter()
        .copied()
        .filter(|label| !known.borrow().contains_key(*label))
        .collect();
    let next = Cell::new(0);
    let some = || async {
        while let Some(label) = missing.get(next.replace(next.get() + 1)) {
            let vector = query_vector(library, &prompt(label)).await.ok_or(())?;
            known.borrow_mut().insert((*label).to_string(), vector);
        }
        Ok::<_, ()>(())
    };
    let all = async { tokio::try_join!(some(), some(), some(), some()) };
    tokio::time::timeout(WAIT, all).await.ok()?.ok()?;
    let known = known.borrow();
    labels
        .iter()
        .map(|label| Some(((*label).to_string(), known.get(*label)?.clone())))
        .collect()
}

pub async fn subject_prompts(library: &Rc<Library>) -> Option<Rc<Prompts>> {
    if let Some(all) = &*library.memory.all_subjects.borrow() {
        return Some(all.clone());
    }
    let labels: Vec<&str> = subjects::names().chain([INTERFACE]).chain(OTHERS).collect();
    let all = Rc::new(vectors_of(library, &labels).await?);
    library.memory.all_subjects.replace(Some(all.clone()));
    Some(all)
}

fn dot(left: &[f64], right: &[f32]) -> f64 {
    left.iter()
        .zip(right)
        .map(|(left, right)| left * f64::from(*right))
        .sum()
}

/// The subject whose prompt is nearest the image, and how near.
pub fn label<'a>(image: &[f32], prompts: &'a Prompts) -> Option<(&'a str, f64)> {
    let mut best: Option<(&str, f64)> = None;
    for (label, prompt) in prompts {
        if prompt.len() == image.len() {
            let score = dot(prompt, image);
            if best.is_none_or(|(_, most)| score > most) {
                best = Some((label, score));
            }
        }
    }
    best
}

/// How near an item is, and its id.
type Scored = (f64, String);

/// Every item's current vectors of one length, texts first and then images.
struct Group {
    ids: Vec<String>,
    numbers: Vec<f32>,
    length: usize,
    texts: usize,
    /// Items that are images, whichever of their vectors a row is.
    photos: HashSet<String>,
}

impl Group {
    fn scores(&self, query: &[f64]) -> Vec<f64> {
        self.numbers
            .chunks_exact(self.length)
            .map(|row| dot(query, row))
            .collect()
    }
}

/// Read once and kept until a vector is written or deleted: searches come far more often.
struct Items {
    written: u64,
    /// How many there are and the newest: a deleted item takes its vectors along.
    held: (i64, i64),
    groups: HashMap<usize, Group>,
    /// Photo searches already answered from these.
    photos: RefCell<HashMap<String, Rc<Vec<Scored>>>>,
}

pub fn floats(vector: &[u8]) -> impl Iterator<Item = f32> + '_ {
    let (numbers, _) = vector.as_chunks::<4>();
    numbers.iter().map(|bytes| f32::from_le_bytes(*bytes))
}

fn items(library: &Library) -> Result<Rc<Items>, String> {
    let database = &library.connection;
    let written = library.memory.written.get();
    let held = database
        .query_row(
            "SELECT COUNT(*), COALESCE(MAX(rowid), 0) FROM item_embeddings",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(failed)?;
    if let Some(items) = &*library.memory.items.borrow() {
        if items.written == written && items.held == held {
            return Ok(items.clone());
        }
    }
    let mut groups: HashMap<usize, Group> = HashMap::new();
    let mut statement = database
        .prepare_cached(
            "SELECT e.item_id, e.kind = 'text', i.kind = 'image', e.dimension, e.vector
             FROM item_embeddings e JOIN items i ON i.id = e.item_id
             WHERE (e.kind = 'text' AND e.model = ?1) OR (e.kind = 'image' AND e.model = ?2)
             ORDER BY e.kind = 'image', e.rowid",
        )
        .map_err(failed)?;
    let mut rows = statement.query([TEXT_MODEL, IMAGE_MODEL]).map_err(failed)?;
    while let Some(row) = rows.next().map_err(failed)? {
        let mut add = || {
            let length = row.get::<_, i64>(3)? as usize;
            let vector = row.get_ref(4)?.as_blob()?;
            if length == 0 || vector.len() != length * 4 {
                return Ok(());
            }
            let group = groups.entry(length).or_insert_with(|| Group {
                ids: Vec::new(),
                numbers: Vec::new(),
                length,
                texts: 0,
                photos: HashSet::new(),
            });
            let id: String = row.get(0)?;
            if row.get(1)? {
                group.texts += 1;
            }
            if row.get(2)? {
                group.photos.insert(id.clone());
            }
            group.ids.push(id);
            group.numbers.extend(floats(vector));
            Ok::<_, rusqlite::Error>(())
        };
        add().map_err(failed)?;
    }
    let items = Rc::new(Items {
        written,
        held,
        groups,
        photos: RefCell::default(),
    });
    library.memory.items.replace(Some(items.clone()));
    Ok(items)
}

/// The best of these that are still in the library, as `which` narrows it, best first and then
/// newest first when `by_age`. Looks up no more of them than it takes to fill the cap.
fn best(
    library: &Library,
    mut scored: Vec<Scored>,
    cap: usize,
    which: &str,
    by_age: bool,
) -> Result<Vec<Value>, String> {
    // Stable, so equal scores keep the order they came in.
    scored.sort_by(|left, right| right.0.total_cmp(&left.0));
    let mut seen = HashSet::new();
    scored.retain(|(_, id)| seen.insert(id.clone()));
    let mut take = cap + 16;
    loop {
        // A tie at the edge goes in whole, for its newest to be picked.
        let edge = scored.get(take - 1).map(|(score, _)| *score);
        let end = edge.map_or(scored.len(), |edge| {
            scored.partition_point(|(score, _)| *score >= edge)
        });
        let ids: Vec<&str> = scored[..end].iter().map(|(_, id)| id.as_str()).collect();
        let sql = format!(
            "SELECT i.id, i.updated_at FROM items i WHERE i.archived = 0 AND {which}
             AND i.id IN (SELECT value FROM json_each(?1))"
        );
        let there: HashMap<String, i64> = library
            .connection
            .prepare_cached(&sql)
            .and_then(|mut statement| {
                statement
                    .query_map([json!(ids).to_string()], |row| {
                        Ok((row.get(0)?, row.get(1)?))
                    })?
                    .collect()
            })
            .map_err(failed)?;
        if there.len() < cap && end < scored.len() {
            take *= 4;
            continue;
        }
        let mut found: Vec<(f64, i64, &str)> = scored[..end]
            .iter()
            .filter_map(|(score, id)| Some((*score, *there.get(id)?, id.as_str())))
            .collect();
        if by_age {
            found.sort_by(|left, right| right.0.total_cmp(&left.0).then(right.1.cmp(&left.1)));
        }
        let ids: Vec<String> = found
            .into_iter()
            .take(cap)
            .map(|(_, _, id)| id.to_string())
            .collect();
        return in_order(library, &ids);
    }
}

/// Items near the query in meaning, without those already found by its words. A photo's text
/// being near does not say what it shows, so its pixels have to be near as well.
pub fn near(
    library: &Library,
    query: &[f64],
    besides: &HashSet<String>,
    only: Option<&[String]>,
    cap: usize,
) -> Result<Vec<Value>, String> {
    let items = items(library)?;
    let Some(group) = items.groups.get(&query.len()) else {
        return Ok(Vec::new());
    };
    let scores = group.scores(query);
    let rows = || group.ids.iter().zip(&scores).enumerate();
    let seen: HashSet<&String> = rows()
        .skip(group.texts)
        .filter(|(_, (_, score))| **score >= FLOOR)
        .map(|(_, (id, _))| id)
        .collect();
    let only = only.map(HashSet::<&String>::from_iter);
    let scored = rows()
        .filter(|(row, (id, score))| {
            **score >= FLOOR
                && only.as_ref().is_none_or(|only| only.contains(id))
                && !besides.contains(*id)
                && (*row >= group.texts || !group.photos.contains(*id) || seen.contains(id))
        })
        .map(|(_, (id, score))| (*score, id.clone()))
        .collect();
    best(library, scored, cap, "1", true)
}

/// The items whose stored vectors are nearest this one's.
pub fn similar(
    library: &Library,
    id: &str,
    by_image: bool,
    vector: &[u8],
    cap: usize,
) -> Result<Vec<Value>, String> {
    let source: Vec<f64> = floats(vector).map(f64::from).collect();
    let items = items(library)?;
    let Some(group) = items.groups.get(&source.len()) else {
        return Ok(Vec::new());
    };
    let rows = group.ids.iter().zip(group.scores(&source)).enumerate();
    let scored = rows
        .filter(|(row, (other, _))| (*row >= group.texts) == by_image && *other != id)
        .map(|(_, (other, score))| (score, other.clone()))
        .collect();
    let which = if by_image {
        "i.kind = 'image'"
    } else {
        "i.kind IN ('article', 'url', 'note', 'quote', 'book')"
    };
    best(library, scored, cap, which, false)
}

/// How well a photo shows one of the wanted subjects, or `None` when it shows something else.
fn photo_score(image: &[f32], prompts: &Prompts, wanted: &[String], known: bool) -> Option<f64> {
    let (mut most, mut most_wanted, mut rival) = (f64::MIN, f64::MIN, f64::MIN);
    let mut shows = "";
    for (label, prompt) in prompts {
        if prompt.len() != image.len() {
            return None;
        }
        let score = dot(prompt, image);
        if !score.is_finite() {
            return None;
        }
        if score > most {
            (most, shows) = (score, label);
        }
        if wanted.contains(label) {
            most_wanted = most_wanted.max(score);
        } else {
            rival = rival.max(score);
        }
    }
    // A description of the user's own has to beat every known subject, not just come near.
    let floor = if known {
        most - PHOTO_AMBIGUITY
    } else {
        rival + PHOTO_AMBIGUITY
    };
    (shows != INTERFACE && most_wanted >= floor).then_some(most_wanted)
}

/// Photos that show what the query describes, for after the matches by text.
pub async fn photos(
    library: &Rc<Library>,
    query: &str,
    only: Option<&[String]>,
    cap: usize,
) -> Result<Vec<Value>, String> {
    let text = trim(query).to_lowercase();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let known: Option<Vec<String>> =
        visual_subjects(&text).map(|found| found.into_iter().map(String::from).collect());
    let is_known = known.is_some();
    let wanted = known.unwrap_or_else(|| vec![text]);
    let load = async {
        let base = subject_prompts(library).await?;
        let mut prompts: Prompts = base.to_vec();
        prompts.extend(vectors_of(library, &SEARCH_ONLY).await?);
        for label in &wanted {
            if !prompts.iter().any(|(known, _)| known == label) {
                let vector = query_vector(library, &format!("a photo of a {label}")).await?;
                prompts.push((label.clone(), vector));
            }
        }
        Some(prompts)
    };
    let Ok(Some(prompts)) = tokio::time::timeout(WAIT, load).await else {
        return Ok(Vec::new());
    };
    let items = items(library)?;
    let key = wanted.join(",");
    let answered = items.photos.borrow().get(&key).cloned();
    let scored = answered.unwrap_or_else(|| {
        let length = prompts[0].1.len();
        let found = items.groups.get(&length).map_or(Vec::new(), |group| {
            let rows = group.ids.iter().zip(group.numbers.chunks_exact(length));
            rows.skip(group.texts)
                .filter(|(id, _)| group.photos.contains(*id))
                .filter_map(|(id, image)| {
                    let score = photo_score(image, &prompts, &wanted, is_known)?;
                    Some((score, id.clone()))
                })
                .collect()
        });
        let found = Rc::new(found);
        let mut answered = items.photos.borrow_mut();
        if answered.len() >= 32 {
            answered.clear();
        }
        answered.insert(key, found.clone());
        found
    });
    // What is remembered is every match, so narrowing comes before the best are picked.
    let mut scored = scored.to_vec();
    if let Some(only) = only.map(HashSet::<&String>::from_iter) {
        scored.retain(|(_, id)| only.contains(id));
    }
    best(library, scored, cap, "i.kind = 'image'", true)
}

/// The ids left out of a Smart Space.
pub fn excluded(library: &Library, space_id: &str) -> Result<Vec<String>, String> {
    strings(
        library,
        "SELECT item_id FROM space_exclusions WHERE space_id = ?1",
        params![space_id],
    )
}
