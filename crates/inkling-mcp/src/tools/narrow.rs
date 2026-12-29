//! Narrows a search or a listing to one kind, one Space, or the days things were saved.

use super::sanitize::{sanitized_internal_error, sanitized_invalid_params};
use crate::params::Narrow;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone as _};
use inkling_ai::Embedder;
use inkling_db::LibraryDb;
use inkling_protocol::{CardPage, CardScope, ItemKind, LibraryCard};
use inkling_search::spaces::space_page;
use rmcp::ErrorData as McpError;
use std::collections::HashSet;
use std::sync::Arc;

/// The most cards read from the library at a time.
const PAGE: u32 = 200;

/// A [`Narrow`] that has been read and understood.
#[derive(Debug, Default)]
pub(super) struct Filter {
    kind: Option<ItemKind>,
    members: Option<HashSet<String>>,
    since: Option<i64>,
    until: Option<i64>,
}

impl Filter {
    pub(super) async fn read(
        db: &LibraryDb,
        embedder: &Arc<dyn Embedder>,
        narrow: &Narrow,
    ) -> Result<Self, McpError> {
        let given = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        let kind = given(&narrow.kind).map(|kind| parse_kind(&kind));
        let since = given(&narrow.since).map(|day| parse_time(&day, false));
        let until = given(&narrow.until).map(|day| parse_time(&day, true));
        let members = match given(&narrow.space) {
            Some(space) => Some(members(db, embedder, &space).await?),
            None => None,
        };
        Ok(Self {
            kind: kind.transpose()?,
            members,
            since: since.transpose()?,
            until: until.transpose()?,
        })
    }

    pub(super) const fn is_open(&self) -> bool {
        self.kind.is_none()
            && self.members.is_none()
            && self.since.is_none()
            && self.until.is_none()
    }

    pub(super) fn keeps(&self, card: &LibraryCard) -> bool {
        self.kind
            .is_none_or(|kind| ItemKind::parse_or_default(&card.kind) == kind)
            && self
                .members
                .as_ref()
                .is_none_or(|members| members.contains(&card.id))
            && self.since.is_none_or(|since| card.created_at >= since)
            && self.until.is_none_or(|until| card.created_at <= until)
    }

    /// A page of the newest saved items that the filter keeps.
    pub(super) async fn page(
        &self,
        db: &LibraryDb,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CardPage, McpError> {
        let size = usize::try_from(limit).unwrap_or(usize::MAX);
        let mut kept: Vec<LibraryCard> = Vec::new();
        let mut at = cursor.map(str::to_owned);
        loop {
            let read = if self.is_open() { limit } else { PAGE };
            let page = db
                .list_cards(&CardScope::Active {}, at.as_deref(), read)
                .await
                .map_err(|e| sanitized_internal_error(&e))?;
            let total = page.total;
            for card in page.cards {
                if !self.keeps(&card) {
                    continue;
                }
                if kept.len() == size {
                    let next = kept.last().map(LibraryDb::cursor_after);
                    return Ok(CardPage {
                        cards: kept,
                        next,
                        total,
                    });
                }
                kept.push(card);
            }
            if page.next.is_none() || (self.is_open() && kept.len() == size) {
                return Ok(CardPage {
                    cards: kept,
                    next: page.next,
                    total,
                });
            }
            at = page.next;
        }
    }
}

/// What the Space called `wanted` holds; a Trail's search is run.
async fn members(
    db: &LibraryDb,
    embedder: &Arc<dyn Embedder>,
    wanted: &str,
) -> Result<HashSet<String>, McpError> {
    let spaces = db
        .list_spaces()
        .await
        .map_err(|e| sanitized_internal_error(&e))?;
    let name = wanted.to_lowercase();
    let space = spaces
        .iter()
        .find(|space| space.id == wanted)
        .or_else(|| {
            spaces
                .iter()
                .find(|space| space.name.to_lowercase() == name)
        })
        .ok_or_else(|| {
            sanitized_invalid_params(&format!("There is no Space called \"{wanted}\""))
        })?;
    let scope = CardScope::Space {
        space_id: space.id.clone(),
    };
    let mut ids = HashSet::new();
    let mut at: Option<String> = None;
    loop {
        let page = space_page(db, Some(embedder), &scope, at.as_deref(), PAGE)
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        ids.extend(page.cards.into_iter().map(|card| card.id));
        match page.next {
            Some(next) => at = Some(next),
            None => return Ok(ids),
        }
    }
}

fn parse_kind(wanted: &str) -> Result<ItemKind, McpError> {
    ItemKind::parse(wanted).ok_or_else(|| {
        let kinds: Vec<&str> = ItemKind::ALL.iter().map(|kind| kind.as_str()).collect();
        sanitized_invalid_params(&format!(
            "There is no kind called \"{wanted}\". Use one of {}",
            kinds.join(", ")
        ))
    })
}

/// A day or a time as epoch milliseconds. Both are the person's own unless a time names its
/// zone, and `is_end` takes all of a day.
fn parse_time(given: &str, is_end: bool) -> Result<i64, McpError> {
    if let Ok(time) = DateTime::parse_from_rfc3339(given) {
        return Ok(time.timestamp_millis());
    }
    let local = if let Ok(day) = NaiveDate::parse_from_str(given, "%Y-%m-%d") {
        if is_end {
            NaiveTime::from_hms_milli_opt(23, 59, 59, 999).map(|time| day.and_time(time))
        } else {
            Some(day.and_time(NaiveTime::MIN))
        }
    } else {
        [
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%dT%H:%M",
            "%Y-%m-%d %H:%M:%S",
            "%Y-%m-%d %H:%M",
        ]
        .into_iter()
        .find_map(|format| NaiveDateTime::parse_from_str(given, format).ok())
    };
    let local = local.ok_or_else(|| {
        sanitized_invalid_params(&format!(
            "\"{given}\" is not a date. Write it like 2026-03-31"
        ))
    })?;
    // An hour that a clock change skips is read as if it had not.
    Ok(Local.from_local_datetime(&local).earliest().map_or_else(
        || local.and_utc().timestamp_millis(),
        |time| time.timestamp_millis(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_the_persons_own_and_its_end_takes_all_of_it() {
        let start = parse_time("2026-03-31", false).expect("day");
        let end = parse_time("2026-03-31", true).expect("day");
        assert_eq!(end - start, 24 * 60 * 60 * 1000 - 1);
        assert_eq!(parse_time("2026-03-31T00:00", true).expect("time"), start);
        assert_eq!(
            parse_time("1970-01-01T01:00:00+01:00", true).expect("zone"),
            0
        );
        for wrong in ["2026-02-31", "yesterday", "31/03/2026"] {
            assert!(parse_time(wrong, false).is_err(), "{wrong}");
        }
    }
}
