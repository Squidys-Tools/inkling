//! What the command line and the MCP server share: how words the user or a model typed become a
//! request, and how an answer's times read.

use crate::service::Session;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime, SecondsFormat, TimeZone, Utc};
use serde_json::{json, Value};
use std::rc::Rc;

/// `ITEM_KINDS` in `packages/contracts/src/item-kinds.ts`.
pub const KINDS: [&str; 9] = [
    "Article", "Image", "Note", "PDF", "Quote", "Video", "Post", "Book", "File",
];

/// What came with something to save.
pub struct Details<'a> {
    pub title: Option<&'a str>,
    pub attribution: Option<&'a str>,
    pub source: Option<&'a str>,
}

impl Details<'_> {
    /// Refuses a detail that what is being saved has no place for, rather than dropping it.
    pub fn check(&self, saving: &str) -> Result<(), String> {
        if saving != "quote" && (self.attribution.is_some() || self.source.is_some()) {
            return Err("Only a quote takes who said it and where it is from.".into());
        }
        if self.title.is_some() && matches!(saving, "quote" | "file") {
            return Err(format!("A {saving} takes no title."));
        }
        Ok(())
    }
}

fn parse_kind(value: &str) -> Result<&'static str, String> {
    let wanted = value.trim();
    KINDS
        .into_iter()
        .find(|kind| kind.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| {
            format!(
                "There is no kind called \"{value}\". Use one of {}.",
                KINDS.join(", ")
            )
        })
}

/// A day or a time as epoch milliseconds. Both are the user's own unless a time names its zone,
/// and `is_end` takes all of a day.
fn parse_time(value: &str, is_end: bool) -> Result<i64, String> {
    let given = value.trim();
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
    let local =
        local.ok_or_else(|| format!("\"{value}\" is not a date. Write it like 2026-03-31."))?;
    // An hour that a clock change skips is read as if it had not.
    let time = Local.from_local_datetime(&local).earliest().map_or_else(
        || local.and_utc().timestamp_millis(),
        |time| time.timestamp_millis(),
    );
    Ok(time)
}

/// The filters a request takes, from a kind, a Space's name or id, and two dates, added to it.
pub async fn narrow(
    session: &Rc<Session>,
    request: &mut Value,
    given: impl Fn(&str) -> Option<String>,
) -> Result<(), String> {
    if let Some(kind) = given("kind") {
        request["kind"] = json!(parse_kind(&kind)?);
    }
    if let Some(since) = given("since") {
        request["since"] = json!(parse_time(&since, false)?);
    }
    if let Some(until) = given("until") {
        request["until"] = json!(parse_time(&until, true)?);
    }
    if let Some(space) = given("space") {
        let spaces = session.call("agentSpaces", json!({})).await?;
        let spaces = spaces.as_array().map_or(&[][..], Vec::as_slice);
        let name = space.trim().to_lowercase();
        let is_named = |space: &&Value| {
            let called = space["name"].as_str().unwrap_or_default();
            called.to_lowercase() == name
        };
        let found = spaces
            .iter()
            .find(|candidate| candidate["id"] == space.as_str())
            .or_else(|| spaces.iter().find(is_named))
            .ok_or_else(|| format!("There is no Space called \"{space}\"."))?;
        request["spaceId"] = found["id"].clone();
    }
    Ok(())
}

pub fn saved_at(item: &Value) -> DateTime<Utc> {
    let millis = item["savedAt"].as_f64().unwrap_or_default() as i64;
    DateTime::from_timestamp_millis(millis).unwrap_or_default()
}

/// Times read as dates, not as numbers.
pub fn dated(mut item: Value) -> Value {
    let at = saved_at(&item).to_rfc3339_opts(SecondsFormat::Millis, true);
    item["savedAt"] = json!(at);
    item
}

pub fn all_dated(mut answer: Value) -> Value {
    if let Some(items) = answer["items"].as_array_mut() {
        for item in items {
            *item = dated(item.take());
        }
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_the_users_own_and_its_end_takes_all_of_it() {
        let start = parse_time("2026-03-31", false).unwrap();
        assert_eq!(
            parse_time("2026-03-31", true).unwrap() - start,
            24 * 60 * 60 * 1000 - 1
        );
        assert_eq!(parse_time(" 2026-03-31T00:00 ", true), Ok(start));
        assert_eq!(parse_time("1970-01-01T01:00:00+01:00", true), Ok(0));
        for wrong in ["2026-02-31", "yesterday", "", "31/03/2026"] {
            assert!(parse_time(wrong, false).is_err(), "{wrong}");
        }
    }
}
