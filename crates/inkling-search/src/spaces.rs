//! What a Space shows. A Regular Space lists its members; a Smart Space runs its
//! saved search each time it loads, by words and by meaning.

use crate::hybrid::{SearchError, SearchOptions, search_library};
use crate::subjects::{mentions_subject, visual_subjects};
use inkling_ai::Embedder;
use inkling_db::LibraryDb;
use inkling_db::repo::spaces::SmartSpace;
use inkling_protocol::{CardPage, CardScope, ItemKind, LibraryCard};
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
        images
            .into_iter()
            .filter(|card| {
                let words = [
                    card.title.as_deref().unwrap_or_default(),
                    card.description.as_deref().unwrap_or_default(),
                    &card.ocr_text,
                ]
                .join(" ");
                mentions_subject(&words, &subjects)
            })
            .collect()
    } else if let Some(text) = text {
        let options = SearchOptions {
            limit: SMART_SPACE_CAP,
            semantic: true,
            instant: false,
        };
        let mut found = search_library(db, embedder, &text, &options).await?;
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
    use inkling_protocol::rpc::{CreateNoteInput, CreateQuoteInput, CreateSpaceInput};
    use inkling_protocol::{SpaceKind, SpaceQuery};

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
}
