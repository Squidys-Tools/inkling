//! When a card was saved, or, in the Trash, when it was moved there.

use chrono::{DateTime, Datelike, Local, TimeZone};
use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::InklingTokens;
use rune::{El, row, text};
use rune_kit::Kit;

/// The height the line adds to a card.
pub(super) const DATE_LINE_HEIGHT: f32 = 28.0;

pub(super) fn date_line(card: &LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    // The shared clock, which the web demo has too.
    let now = DateTime::from_timestamp_millis(inkling_core::now_millis())
        .unwrap_or_default()
        .with_timezone(&Local);
    row()
        .key(format!("card-date-{}", card.id))
        .w_full()
        .h(DATE_LINE_HEIGHT)
        .items_center()
        .px(14.0)
        .child(
            text(label(card, &now))
                .font(inkling_rune_kit::sized(k.ty.mono, 10.5))
                .color(t.faint),
        )
}

fn label<Tz: TimeZone>(card: &LibraryCard, now: &DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    // Moving an item to the Trash is its last write.
    let stamp = if card.archived {
        card.updated_at
    } else {
        card.created_at
    };
    let when = when(stamp, now);
    // A post shows the date it was posted, so its line says which date this one is.
    let lead = if card.archived {
        "Trashed"
    } else if ItemKind::parse_or_default(&card.kind) == ItemKind::Post {
        "Saved"
    } else {
        return when;
    };
    let when = if when == "Just now" || when == "Today" {
        when.to_lowercase()
    } else {
        when
    };
    format!("{lead} {when}")
}

fn when<Tz: TimeZone>(stamp: i64, now: &DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let age = now.timestamp_millis() - stamp;
    if age < 60 * 60 * 1000 {
        return "Just now".to_owned();
    }
    if age < 24 * 60 * 60 * 1000 {
        return "Today".to_owned();
    }
    let Some(saved) = now.timezone().timestamp_millis_opt(stamp).single() else {
        return String::new();
    };
    // A date in the current year leaves the year out.
    let format = if saved.year() == now.year() {
        "%-d %b"
    } else {
        "%-d %b %Y"
    };
    saved.format(format).to_string()
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    #[test]
    fn recent_saves_are_named_and_older_ones_dated() {
        let now = Utc.with_ymd_and_hms(2026, 6, 15, 12, 0, 0).unwrap();
        let ago = |hours: i64| now.timestamp_millis() - hours * 60 * 60 * 1000;
        assert_eq!(when(ago(0), &now), "Just now");
        assert_eq!(when(ago(5), &now), "Today");
        assert_eq!(when(ago(48), &now), "13 Jun");
        assert_eq!(when(ago(24 * 200), &now), "27 Nov 2025");
    }
}
