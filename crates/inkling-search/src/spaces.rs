//! What a Space shows. A Regular Space lists its members; a Smart Space runs its
//! saved search each time it loads, by words and by meaning.

use crate::colors::{self, ColorQuery};
use crate::hybrid::{SearchError, SearchOptions, search_words};
use crate::photos;
use crate::subjects::{mentions_subject, visual_subjects};
use inkling_ai::Embedder;
use inkling_db::LibraryDb;
use inkling_db::repo::spaces::SmartSpace;
use inkling_protocol::{CardPage, CardScope, ItemKind, LibraryCard};
use std::collections::HashMap;
use std::sync::Arc;

/// A Smart Space is a ranked search: its best matches, in one page.
const SMART_SPACE_CAP: u32 = 200;

/// A page of the cards in `scope`.
///
/// # Errors
/// Returns [`SearchError`] on database failure.
pub async fn space_page(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
    scope: &CardScope,
    cursor: Option<&str>,
    limit: u32,
) -> Result<CardPage, SearchError> {
    if let CardScope::Space { space_id } = scope
        && let Some(space) = db.smart_space(space_id).await?
    {
        let (cards, total) = smart_matches(db, embedder, &space).await?;
        // The cursor counts the cards already shown; each page runs the search again.
        let shown: usize = cursor.and_then(|at| at.parse().ok()).unwrap_or(0);
        let size = usize::try_from(limit.max(1)).unwrap_or(usize::MAX);
        let end = shown.saturating_add(size);
        let next = (end < cards.len()).then(|| end.to_string());
        return Ok(CardPage {
            cards: cards.into_iter().skip(shown).take(size).collect(),
            next,
            total,
        });
    }
    Ok(db.list_cards(scope, cursor, limit).await?)
}

/// Random cards from the library or from one Space.
///
/// # Errors
/// Returns [`SearchError`] on database failure.
pub async fn shuffle(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
    space_id: Option<&str>,
    limit: u32,
) -> Result<Vec<LibraryCard>, SearchError> {
    if let Some(id) = space_id
        && let Some(space) = db.smart_space(id).await?
    {
        let (cards, _) = smart_matches(db, embedder, &space).await?;
        let ids: Vec<String> = cards.into_iter().map(|card| card.id).collect();
        return Ok(db.shuffle_among(&ids, limit).await?);
    }
    Ok(db.shuffle(space_id, limit).await?)
}

/// The cards a Smart Space shows, and how many items match.
async fn smart_matches(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
    space: &SmartSpace,
) -> Result<(Vec<LibraryCard>, u64), SearchError> {
    let field = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let text = field(&space.query.text);
    let kind = match field(&space.query.kind) {
        None => None,
        Some(raw) => match ItemKind::parse(&raw) {
            Some(kind) => Some(kind),
            None => return Ok((Vec::new(), 0)),
        },
    };
    let named = text.as_deref().unwrap_or(&space.name);
    let subjects = kind.is_none().then(|| visual_subjects(named)).flatten();

    let cap = usize::try_from(SMART_SPACE_CAP).unwrap_or(usize::MAX);
    let mut matches = if let Some(subjects) = subjects {
        let (images, _) = db
            .recent_cards(Some(ItemKind::Image), &space.excluded, u64::from(u32::MAX))
            .await?;
        let judged = match embedder {
            Some(model) => photos::judge(db, model, &subjects).await?,
            None => HashMap::new(),
        };
        // Photos that show the subject, best first, then ones not yet looked at that say
        // its name. A screenshot called cat.png that has been looked at is not a cat.
        let (mut seen, mut named) = (Vec::new(), Vec::new());
        for card in images {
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
                    if mentions_subject(&words, &subjects) {
                        named.push(card);
                    }
                }
            }
        }
        seen.sort_by(|a, b| b.0.total_cmp(&a.0));
        seen.into_iter()
            .map(|(_, card)| card)
            .chain(named)
            .collect()
    } else if let Some(text) = text {
        let options = SearchOptions {
            limit: SMART_SPACE_CAP,
            semantic: true,
            instant: false,
        };
        let mut found = search_words(db, embedder, &text, &options).await?;
        // A Trail of only colors also holds the images that show them.
        let asked = ColorQuery::read(&text);
        if asked.only_colors() {
            found = colors::rank(db, found, &asked, SMART_SPACE_CAP).await?;
        }
        found.retain(|card| {
            !space.excluded.contains(&card.id)
                && kind.is_none_or(|kind| card.kind.eq_ignore_ascii_case(kind.as_str()))
        });
        found
    } else {
        return Ok(db
            .recent_cards(kind, &space.excluded, u64::from(SMART_SPACE_CAP))
            .await?);
    };
    let total = u64::try_from(matches.len()).unwrap_or(u64::MAX);
    matches.truncate(cap);
    Ok((matches, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::search_library;
    use inkling_ai::AiError;
    use inkling_db::repo::items::NewFileItem;
    use inkling_protocol::rpc::{CreateNoteInput, CreateQuoteInput, CreateSpaceInput};
    use inkling_protocol::{SimilarityBy, SpaceKind, SpaceQuery};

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

    async fn smart(
        db: &LibraryDb,
        name: &str,
        text: Option<&str>,
        kind: Option<&str>,
    ) -> CardScope {
        let space = db
            .create_space(CreateSpaceInput {
                name: name.to_owned(),
                color: None,
                query: Some(SpaceQuery {
                    text: text.map(str::to_owned),
                    kind: kind.map(str::to_owned),
                }),
                kind: Some(SpaceKind::Smart),
            })
            .await
            .expect("space");
        CardScope::Space { space_id: space.id }
    }

    async fn shown(db: &LibraryDb, scope: &CardScope) -> Vec<String> {
        space_page(db, None, scope, None, 200)
            .await
            .expect("page")
            .cards
            .into_iter()
            .map(|card| card.id)
            .collect()
    }

    #[tokio::test]
    async fn smart_space_skips_trashed_and_removed_items_and_filters_by_kind() {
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
        for text in [Some("systems"), None] {
            let scope = smart(&db, "Rust Notes", text, Some("nOtE")).await;
            let CardScope::Space { space_id } = &scope else {
                unreachable!()
            };
            db.remove_from_space(space_id, &removed)
                .await
                .expect("remove");
            assert_eq!(
                shown(&db, &scope).await,
                std::slice::from_ref(&kept),
                "text {text:?}"
            );
            let drawn = shuffle(&db, None, Some(space_id), 10)
                .await
                .expect("shuffle");
            assert_eq!(drawn.len(), 1);
        }
    }

    #[tokio::test]
    async fn smart_space_pages_reach_every_match_once() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        for index in 0..5 {
            note(&db, &format!("Kiln {index}"), "glaze").await;
        }
        let scope = smart(&db, "Glazes", Some("glaze"), None).await;
        let mut seen = std::collections::HashSet::new();
        let mut cursor = None;
        loop {
            let page = space_page(&db, None, &scope, cursor.as_deref(), 2)
                .await
                .expect("page");
            assert_eq!(page.total, 5);
            for card in page.cards {
                assert!(seen.insert(card.id), "a card came twice");
            }
            cursor = page.next;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(seen.len(), 5);
    }

    #[tokio::test]
    async fn a_space_named_for_a_subject_does_not_list_everything() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        note(&db, "Cat food order", "Two bags").await;
        let cats = smart(&db, "Cats", None, None).await;
        assert_eq!(shown(&db, &cats).await, Vec::<String>::new());
        let all = smart(&db, "Inbox", None, None).await;
        assert_eq!(shown(&db, &all).await.len(), 1);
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
        let trail = smart(&db, "Cats", None, None).await;
        let page = space_page(&db, Some(&model), &trail, None, 10)
            .await
            .expect("page");
        let shown: Vec<&str> = page.cards.iter().map(|card| card.id.as_str()).collect();
        assert_eq!(shown, [tabby.as_str(), unseen.as_str()]);
    }
}
