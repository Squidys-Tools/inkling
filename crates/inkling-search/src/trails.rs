//! Turns each Trail, a saved search inkling no longer makes, into a Pile of what it finds.

use crate::colors::{self, ColorQuery};
use crate::hybrid::{SearchError, SearchOptions, search_words};
use crate::photos;
use crate::subjects::{mentions_subject, visual_subjects};
use inkling_ai::Embedder;
use inkling_db::LibraryDb;
use inkling_db::repo::spaces::Trail;
use inkling_protocol::{ItemKind, LibraryCard};
use std::collections::HashMap;
use std::sync::Arc;

/// A Trail of words is a ranked search: it held its best matches.
const SEARCH_CAP: u32 = 200;

/// Makes every Trail a Pile holding what its search finds now, without what the person took
/// out of it, and returns how many there were. Older libraries, and backups made from them,
/// still hold Trails. One that fails stays as it is for the next call.
///
/// # Errors
/// Returns [`SearchError`] on database failure.
pub async fn convert_trails(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
) -> Result<usize, SearchError> {
    let trails = db.trails().await?;
    for trail in &trails {
        let mut found = matches(db, embedder, trail).await?;
        found.retain(|card| !trail.excluded.contains(&card.id));
        let ids: Vec<String> = found.into_iter().map(|card| card.id).collect();
        db.keep_trail_as_pile(&trail.id, &ids).await?;
    }
    Ok(trails.len())
}

/// The cards a Trail's search finds.
async fn matches(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
    trail: &Trail,
) -> Result<Vec<LibraryCard>, SearchError> {
    let field = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let text = field(&trail.query.text);
    let kind = match field(&trail.query.kind) {
        None => None,
        Some(raw) => match ItemKind::parse(&raw) {
            Some(kind) => Some(kind),
            None => return Ok(Vec::new()),
        },
    };
    let named = text.as_deref().unwrap_or(&trail.name);
    let subjects = kind.is_none().then(|| visual_subjects(named)).flatten();

    if let Some(subjects) = subjects {
        return photos_of(db, embedder, &subjects).await;
    }
    let Some(text) = text else {
        return Ok(db.all_cards_of(kind).await?);
    };
    let options = SearchOptions {
        limit: SEARCH_CAP,
        semantic: true,
        instant: false,
    };
    let mut found = search_words(db, embedder, &text, &options).await?;
    // A Trail of only colors also held the images that show them.
    let asked = ColorQuery::read(&text);
    if asked.only_colors() {
        found = colors::rank(db, found, &asked, SEARCH_CAP).await?;
    }
    found.retain(|card| kind.is_none_or(|kind| card.kind.eq_ignore_ascii_case(kind.as_str())));
    Ok(found)
}

/// Photos that show one of `subjects`, best first, then ones not yet looked at that say its
/// name. A screenshot called cat.png that has been looked at is not a cat.
async fn photos_of(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
    subjects: &[&'static str],
) -> Result<Vec<LibraryCard>, SearchError> {
    let judged = match embedder {
        Some(model) => photos::judge(db, model, subjects).await?,
        None => HashMap::new(),
    };
    let (mut seen, mut named) = (Vec::new(), Vec::new());
    for card in db.all_cards_of(Some(ItemKind::Image)).await? {
        match judged.get(&card.id) {
            Some(Some(score)) => seen.push((*score, card)),
            Some(None) => {}
            None => {
                let words = [
                    card.title.as_deref().unwrap_or_default(),
                    card.description.as_deref().unwrap_or_default(),
                    &card.ocr_text,
                ]
                .join(" ");
                if mentions_subject(&words, subjects) {
                    named.push(card);
                }
            }
        }
    }
    seen.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(seen
        .into_iter()
        .map(|(_, card)| card)
        .chain(named)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::search_library;
    use inkling_ai::AiError;
    use inkling_db::entities::{space, space_exclusion};
    use inkling_db::repo::items::NewFileItem;
    use inkling_protocol::rpc::{CreateNoteInput, CreateQuoteInput};
    use inkling_protocol::{CardScope, SimilarityBy};
    use sea_orm::{ActiveModelTrait, Set};

    async fn note(db: &LibraryDb, title: &str, body: &str) -> String {
        db.create_note(CreateNoteInput {
            title: Some(title.to_owned()),
            body: body.to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note")
        .detail
        .id
    }

    /// Writes a Trail the way earlier versions stored it.
    async fn trail(db: &LibraryDb, name: &str, query: &str, excluded: &[&String]) {
        space::ActiveModel {
            id: Set(name.to_owned()),
            name: Set(name.to_owned()),
            color: Set("green".to_owned()),
            query: Set(query.to_owned()),
            kind: Set("smart".to_owned()),
            position: Set(3),
            created_at: Set(1),
            updated_at: Set(1),
        }
        .insert(db.conn())
        .await
        .expect("trail");
        for id in excluded {
            space_exclusion::ActiveModel {
                space_id: Set(name.to_owned()),
                item_id: Set((*id).clone()),
                excluded_at: Set(1),
            }
            .insert(db.conn())
            .await
            .expect("taken out");
        }
    }

    async fn held(db: &LibraryDb, id: &str) -> Vec<String> {
        let scope = CardScope::Space {
            space_id: id.to_owned(),
        };
        let page = db.list_cards(&scope, None, 200).await.expect("page");
        let mut ids: Vec<String> = page.cards.into_iter().map(|card| card.id).collect();
        ids.sort();
        ids
    }

    #[tokio::test]
    async fn a_trail_becomes_a_pile_of_what_it_found() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let kept = note(&db, "Rust Design", "systems notes").await;
        let trashed = note(&db, "Old Rust Draft", "systems notes").await;
        db.set_archived(&trashed, true).await.expect("trash");
        let removed = note(&db, "Muted Rust Note", "systems notes").await;
        db.create_quote(CreateQuoteInput {
            body: "Rust systems quote".to_owned(),
            attribution: None,
            source_url: None,
            metadata: None,
            sample: None,
        })
        .await
        .expect("quote");
        // A lowercase kind must match the stored "Note".
        trail(
            &db,
            "words",
            r#"{"text":"systems","kind":"nOtE"}"#,
            &[&removed],
        )
        .await;
        trail(&db, "kind", r#"{"kind":"Note"}"#, &[&removed]).await;
        trail(&db, "unknown", r#"{"kind":"Hologram"}"#, &[]).await;

        assert_eq!(convert_trails(&db, None).await.expect("convert"), 3);
        for id in ["words", "kind"] {
            assert_eq!(held(&db, id).await, std::slice::from_ref(&kept), "{id}");
        }
        assert_eq!(held(&db, "unknown").await, [] as [String; 0]);
        let spaces = db.list_spaces().await.expect("spaces");
        assert_eq!(spaces.len(), 3, "each keeps its place, even an empty one");
        assert_eq!(spaces[0].position, 3);
        assert_eq!(spaces[0].color, inkling_protocol::SpaceColor::Green);

        // From here it is a Pile: it holds what it holds, and an item taken out stays out.
        note(&db, "Newer Rust", "systems notes").await;
        db.remove_from_space("words", &kept).await.expect("remove");
        assert_eq!(convert_trails(&db, None).await.expect("again"), 0);
        assert_eq!(held(&db, "words").await, [] as [String; 0]);
    }

    #[tokio::test]
    async fn a_trail_of_a_kind_keeps_more_than_a_page() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        for index in 0..205 {
            note(&db, &format!("Kiln {index}"), "glaze").await;
        }
        trail(&db, "notes", r#"{"kind":"Note"}"#, &[]).await;
        convert_trails(&db, None).await.expect("convert");
        let spaces = db.list_spaces().await.expect("spaces");
        assert_eq!(spaces[0].item_count, Some(205));
    }

    #[tokio::test]
    async fn a_trail_named_for_a_subject_does_not_take_everything() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        note(&db, "Cat food order", "Two bags").await;
        trail(&db, "Cats", "{}", &[]).await;
        trail(&db, "Inbox", "{}", &[]).await;
        convert_trails(&db, None).await.expect("convert");
        assert_eq!(held(&db, "Cats").await, [] as [String; 0]);
        assert_eq!(held(&db, "Inbox").await.len(), 1);
    }

    /// Says words and pictures share three directions: cats, screenshots and the rest.
    struct Seeing;

    impl Embedder for Seeing {
        fn model_id(&self) -> &'static str {
            "seeing-test"
        }

        fn dimensions(&self) -> usize {
            3
        }

        fn embed(&self, text: &str) -> Result<Vec<f32>, AiError> {
            Ok(if text.ends_with("of a cat") {
                vec![1.0, 0.0, 0.0]
            } else if text.starts_with("a screenshot") {
                vec![0.0, 1.0, 0.0]
            } else {
                vec![0.0, 0.0, 1.0]
            })
        }

        fn picture_model(&self) -> Option<&str> {
            Some("seeing-pictures")
        }

        fn similarity_floor(&self) -> f32 {
            0.5
        }
    }

    async fn picture(db: &LibraryDb, title: &str, seen: Option<[f32; 3]>) -> String {
        let id = db
            .create_file_item(NewFileItem {
                id: title.to_owned(),
                kind: ItemKind::Image,
                title: title.to_owned(),
                source_label: None,
                local_asset_path: format!("assets/items/{title}/{title}"),
                metadata: serde_json::Map::new(),
            })
            .await
            .expect("picture")
            .detail
            .id;
        if let Some(seen) = seen {
            db.upsert_embedding(&id, SimilarityBy::Image, "seeing-pictures", &seen)
                .await
                .expect("seen");
        }
        id
    }

    #[tokio::test]
    async fn photos_are_found_by_what_is_in_them() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let tabby = picture(&db, "IMG_1", Some([0.9, 0.1, 0.0])).await;
        picture(&db, "cat.png", Some([0.1, 0.9, 0.0])).await;
        let unseen = picture(&db, "kitten.jpg", None).await;
        let order = note(&db, "Cat food order", "Two bags").await;
        let model: Arc<dyn Embedder> = Arc::new(Seeing);

        // Search keeps the matches by words first, then adds the photo.
        let found = search_library(&db, Some(&model), "cat", &SearchOptions::default())
            .await
            .expect("search");
        let found: Vec<&str> = found.iter().map(|card| card.id.as_str()).collect();
        assert!(found.contains(&order.as_str()));
        assert_eq!(found.last(), Some(&tabby.as_str()));

        // A Trail of photos goes by the pixels, and by the name only until they are seen.
        trail(&db, "Cats", "{}", &[]).await;
        convert_trails(&db, Some(&model)).await.expect("convert");
        assert_eq!(held(&db, "Cats").await, [tabby, unseen]);
    }
}
