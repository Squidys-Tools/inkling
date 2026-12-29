//! Finding photos by what is in them.
//!
//! The text and picture models share a space, but a photo is only about 0.03 to 0.09 from
//! the words that describe it, too little for a fixed floor to tell a cat from a
//! screenshot. So each photo is weighed against many prompts at once, a screenshot prompt
//! and unrelated subjects among them, and counts only where nothing else explains it better.

use crate::subjects::{SUBJECT_WORDS, visual_subjects};
use inkling_ai::Embedder;
use inkling_db::{DbError, LibraryDb};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

const INTERFACE: &str = "interface";
const INTERFACE_PROMPT: &str = "a screenshot of a computer screen with text";

/// Subjects that compete with the listed ones, so a fox or a pizza is taken for something
/// else instead of the nearest listed subject. Picked on real Nomic vectors: none of them
/// outscores a listed subject on its own photos.
const OTHERS: &str = "person,people,baby,child,face,selfie,wedding,food,meal,dish,drink,bread,\
salad,sushi,soup,bridge,kitchen,bedroom,parking lot,boat,ship,airplane,helicopter,bus,\
motorcycle,rocket,lake,waterfall,ocean,sky,cloud,sunset,desert,ice,cave,forest,jungle,bear,\
lion,tiger,leopard,giraffe,zebra,monkey,gorilla,deer,cow,sheep,goat,rabbit,squirrel,mouse,\
hamster,bat,fish,shark,whale,dolphin,frog,snake,lizard,insect,butterfly,bee,spider,crab,\
object,machine,computer,phone,keyboard,book,toy,doll,furniture,chair,table,sofa,bed,lamp,\
bottle,shoe,bag,clothing,instrument,guitar,chart,diagram,sign,logo,pattern,texture";

/// Vehicles and canids that search also weighs, as the likeliest to be taken for a listed one.
const CONFUSERS: [&str; 3] = ["truck", "wolf", "tractor"];

/// How far a listed subject may trail the best prompt and still count, which keeps the dog
/// that is nearly a wolf and the car in the background.
const AMBIGUITY: f32 = 0.005;

/// A label and its prompt's vector.
type Prompt = (String, Arc<[f32]>);

/// Prompt vectors by model and label.
type Embedded = HashMap<(String, &'static str), Arc<[f32]>>;

/// The fixed prompts, each embedded once for as long as the app runs.
static EMBEDDED: LazyLock<Mutex<Embedded>> = LazyLock::new(Mutex::default);

fn listed() -> impl Iterator<Item = &'static str> {
    SUBJECT_WORDS
        .iter()
        .map(|(subject, _)| *subject)
        .chain([INTERFACE])
        .chain(OTHERS.split(','))
}

fn prompt_for(label: &str) -> String {
    if label == INTERFACE {
        INTERFACE_PROMPT.to_owned()
    } else {
        format!("a photo of a {label}")
    }
}

/// Vectors for `fixed` labels and for `asked`, the words of one query, which are not kept.
/// `None` unless every one of them is there: a missing prompt would let another win.
async fn prompts(
    model: &Arc<dyn Embedder>,
    fixed: Vec<&'static str>,
    asked: Option<String>,
) -> Option<Vec<Prompt>> {
    let model = Arc::clone(model);
    tokio::task::spawn_blocking(move || {
        let id = model.model_id().to_owned();
        let embed = |label: &str| {
            model
                .embed_query(&prompt_for(label))
                .ok()
                .map(Arc::<[f32]>::from)
        };
        let mut out = Vec::with_capacity(fixed.len() + 1);
        for label in fixed {
            let key = (id.clone(), label);
            let lock = || EMBEDDED.lock().unwrap_or_else(PoisonError::into_inner);
            let known = lock().get(&key).map(Arc::clone);
            let vector = if let Some(vector) = known {
                vector
            } else {
                let vector = embed(label)?;
                lock().insert(key, Arc::clone(&vector));
                vector
            };
            out.push((label.to_owned(), vector));
        }
        if let Some(asked) = asked {
            let vector = embed(&asked)?;
            out.push((asked, vector));
        }
        Some(out)
    })
    .await
    .ok()
    .flatten()
}

fn score(image: &[f32], prompt: &[f32]) -> Option<f32> {
    let score: f32 = image.iter().zip(prompt).map(|(a, b)| a * b).sum();
    (image.len() == prompt.len() && score.is_finite()).then_some(score)
}

/// The label whose prompt is nearest the photo, and how near.
fn nearest<'a>(image: &[f32], prompts: &'a [Prompt]) -> Option<(&'a str, f32)> {
    prompts
        .iter()
        .filter_map(|(label, prompt)| Some((label.as_str(), score(image, prompt)?)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// How well a photo shows one of `wanted`, or `None` if something else explains it better.
/// A listed subject may trail the best by a little; a description of the person's own must
/// beat every other prompt, or weakly related photos would follow every search.
fn shows(image: &[f32], wanted: &[String], prompts: &[Prompt], listed: bool) -> Option<f32> {
    let (mut best, mut best_label) = (f32::NEG_INFINITY, "");
    let (mut theirs, mut other) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for (label, prompt) in prompts {
        let score = score(image, prompt)?;
        if score > best {
            (best, best_label) = (score, label);
        }
        if wanted.contains(label) {
            theirs = theirs.max(score);
        } else {
            other = other.max(score);
        }
    }
    let floor = if listed {
        best - AMBIGUITY
    } else {
        other + AMBIGUITY
    };
    (best_label != INTERFACE && theirs >= floor).then_some(theirs)
}

/// The pictures that have been looked at with the model `words` shares a space with.
async fn pictures(
    db: &LibraryDb,
    words: &Arc<dyn Embedder>,
) -> Result<Vec<(String, Vec<f32>)>, DbError> {
    match words.picture_model() {
        Some(model) if words.is_ready() => db.picture_vectors(model).await,
        _ => Ok(Vec::new()),
    }
}

/// The ids of photos that show what `query` describes, best first.
pub(crate) async fn showing(
    db: &LibraryDb,
    words: &Arc<dyn Embedder>,
    query: &str,
) -> Result<Vec<String>, DbError> {
    let images = pictures(db, words).await?;
    if images.is_empty() {
        return Ok(Vec::new());
    }
    let query = query.trim().to_lowercase();
    let subjects = visual_subjects(&query);
    let wanted: Vec<String> = match &subjects {
        Some(subjects) => subjects.iter().map(|s| (*s).to_owned()).collect(),
        None => vec![query.clone()],
    };
    let fixed: Vec<&'static str> = listed().chain(CONFUSERS).collect();
    // A description that is already a prompt must not compete with itself.
    let asked = (subjects.is_none() && !fixed.contains(&query.as_str())).then(|| query.clone());
    let Some(prompts) = prompts(words, fixed, asked).await else {
        return Ok(Vec::new());
    };
    let mut found: Vec<(String, f32)> = images
        .into_iter()
        .filter_map(|(id, image)| {
            let score = shows(&image, &wanted, &prompts, subjects.is_some())?;
            Some((id, score))
        })
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    Ok(found.into_iter().map(|(id, _)| id).collect())
}

/// What each looked-at picture is mostly of: its score if that is one of `subjects`, and
/// `None` if it is something else. A picture missing here could not be judged.
pub(crate) async fn judge(
    db: &LibraryDb,
    words: &Arc<dyn Embedder>,
    subjects: &[&str],
) -> Result<HashMap<String, Option<f32>>, DbError> {
    let images = pictures(db, words).await?;
    if images.is_empty() {
        return Ok(HashMap::new());
    }
    let Some(prompts) = prompts(words, listed().collect(), None).await else {
        return Ok(HashMap::new());
    };
    Ok(images
        .into_iter()
        .filter_map(|(id, image)| {
            let (label, score) = nearest(&image, &prompts)?;
            Some((id, subjects.contains(&label).then_some(score)))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prompts on their own axes, so a picture's vector says its score for each.
    fn axes(labels: &[&str]) -> Vec<Prompt> {
        labels
            .iter()
            .enumerate()
            .map(|(at, label)| {
                let mut vector = vec![0.0; labels.len()];
                vector[at] = 1.0;
                ((*label).to_owned(), vector.into())
            })
            .collect()
    }

    #[test]
    fn a_photo_counts_only_where_nothing_else_explains_it_better() {
        let prompts = axes(&["car", "cat", "dog", "truck", "wolf", INTERFACE, "teapot"]);
        let image = |car, cat, dog, truck, wolf, screen, teapot| {
            [car, cat, dog, truck, wolf, screen, teapot]
        };
        let car = vec!["car".to_owned()];
        let of_car = |image: [f32; 7]| shows(&image, &car, &prompts, true);
        assert_eq!(
            of_car(image(0.06, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)),
            Some(0.06)
        );
        assert_eq!(of_car(image(0.0, 0.08, 0.0, 0.0, 0.0, 0.0, 0.0)), None);
        assert_eq!(of_car(image(0.06, 0.0, 0.0, 0.09, 0.0, 0.0, 0.0)), None);
        // Nearly a wolf is still a dog; a screen of a cat is a screen.
        let dog = vec!["dog".to_owned()];
        let near = image(0.0, 0.0, 0.067, 0.0, 0.07, 0.0, 0.0);
        assert_eq!(shows(&near, &dog, &prompts, true), Some(0.067));
        let screen = image(0.0, 0.079, 0.0, 0.0, 0.0, 0.08, 0.0);
        assert_eq!(shows(&screen, &["cat".to_owned()], &prompts, true), None);
        // The person's own words get no such allowance.
        let teapot = vec!["teapot".to_owned()];
        let clear = image(0.06, 0.0, 0.0, 0.0, 0.0, 0.0, 0.08);
        let close = image(0.06, 0.0, 0.0, 0.0, 0.0, 0.0, 0.064);
        assert_eq!(shows(&clear, &teapot, &prompts, false), Some(0.08));
        assert_eq!(shows(&close, &teapot, &prompts, false), None);
        // A vector of another size is not judged.
        assert_eq!(shows(&[1.0], &car, &prompts, true), None);
        assert_eq!(nearest(&[1.0], &prompts), None);
    }
}
