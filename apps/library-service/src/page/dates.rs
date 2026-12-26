//! Dates as pages write them, read as V8's `Date.parse` reads them.

use chrono::{DateTime, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Utc};
use regex::Regex;
use std::sync::LazyLock;

/// `normalizePublishedDate` in `packages/ingestion/src/url.ts`.
pub fn published(value: &str) -> Option<String> {
    parse(crate::text::trim(value)).map(iso)
}

pub fn iso(date: DateTime<Utc>) -> String {
    date.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub fn parse(text: &str) -> Option<DateTime<Utc>> {
    standard(text).or_else(|| Loose::default().read(text))
}

fn local(date: NaiveDateTime) -> Option<DateTime<Utc>> {
    let date = date.and_local_timezone(Local);
    date.earliest().map(|date| date.to_utc())
}

/// A day alone is the day in UTC, and a time without its zone is this computer's.
fn standard(text: &str) -> Option<DateTime<Utc>> {
    static ISO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^([0-9]{4})(?:-([0-9]{2})(?:-([0-9]{2}))?)?(?:T([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]+))?)?(Z|[+-][0-9]{2}:[0-9]{2})?)?$",
        )
        .expect("a valid pattern")
    });
    let parts = ISO.captures(text)?;
    let number = |at: usize, missing: u32| {
        let part = parts.get(at);
        part.map_or(Some(missing), |part| part.as_str().parse().ok())
    };
    let day = NaiveDate::from_ymd_opt(number(1, 0)? as i32, number(2, 1)?, number(3, 1)?)?;
    let thousandths = parts.get(7).map_or(0, |part| {
        let digits: String = part.as_str().chars().chain("000".chars()).take(3).collect();
        digits.parse().unwrap_or(0)
    });
    let time =
        NaiveTime::from_hms_milli_opt(number(4, 0)?, number(5, 0)?, number(6, 0)?, thousandths);
    let date = day.and_time(time?);
    match parts.get(8).map(|zone| zone.as_str()) {
        None if parts.get(4).is_some() => local(date),
        None | Some("Z") => Some(date.and_utc()),
        Some(zone) => {
            let minutes = zone[1..3].parse::<i64>().ok()? * 60 + zone[4..].parse::<i64>().ok()?;
            let ahead = if zone.starts_with('-') {
                -minutes
            } else {
                minutes
            };
            date.and_utc().checked_sub_signed(TimeDelta::minutes(ahead))
        }
    }
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// What V8 makes of the rest: a month's name or numbers in either order, and a time.
#[derive(Default)]
struct Loose {
    days: Vec<i64>,
    month: Option<i64>,
    time: Vec<i64>,
    is_time_done: bool,
    afternoon: Option<bool>,
    zone: Option<i64>,
}

impl Loose {
    fn read(mut self, text: &str) -> Option<DateTime<Utc>> {
        let letters: Vec<char> = text.chars().collect();
        let mut at = 0;
        let mut has_number = false;
        while let Some(&letter) = letters.get(at) {
            let run =
                |is: fn(&char) -> bool| letters[at..].iter().take_while(|one| is(one)).count();
            if letter.is_ascii_digit() {
                has_number = true;
                let length = run(char::is_ascii_digit);
                let number: String = letters[at..at + length].iter().collect();
                at += length;
                // The parts of a second are read as thousandths.
                let number = if self.time.len() == 3 && !self.is_time_done {
                    format!("{number:0<3}")[..3].parse()
                } else {
                    number.parse()
                };
                at += self.number(number.ok()?, letters.get(at))?;
            } else if letter.is_ascii_alphabetic() {
                let length = run(char::is_ascii_alphabetic);
                let word: String = letters[at..at + length].iter().collect();
                at += length;
                self.word(&word.to_ascii_lowercase(), has_number)?;
                at += usize::from(self.month.is_some() && letters.get(at) == Some(&'-'));
            } else if matches!(letter, '+' | '-') && (self.zone.is_some() || !self.time.is_empty())
            {
                let rest: String = letters[at + 1..].iter().collect();
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                let value: i64 = digits.parse().ok()?;
                at += 1 + digits.len();
                let minutes = if letters.get(at) == Some(&':') {
                    let more: String = rest[digits.len() + 1..].chars().take(2).collect();
                    at += 1 + more.len();
                    value * 60 + more.parse::<i64>().ok()?
                } else if digits.len() <= 2 {
                    value * 60
                } else {
                    value / 100 * 60 + value % 100
                };
                self.zone = Some(if letter == '-' { -minutes } else { minutes });
            } else if letter == '(' {
                let end = letters[at..].iter().position(|one| *one == ')');
                at = end.map_or(letters.len(), |end| at + end + 1);
            } else if has_number && matches!(letter, '+' | '-' | ')') {
                return None;
            } else {
                at += 1;
            }
        }
        self.date()
    }

    /// Answers how many letters after the number belong to it.
    fn number(&mut self, number: i64, next: Option<&char>) -> Option<usize> {
        let is_in_time = !self.time.is_empty() && !self.is_time_done;
        if next == Some(&':') && !self.is_time_done && self.time.len() < 2 {
            self.time.push(number);
            return Some(1);
        }
        if is_in_time {
            self.time.push(number);
            self.is_time_done = next != Some(&'.');
            let is_ended = next.is_none_or(|next| {
                next.is_whitespace() || matches!(next, '.' | '+' | '-' | 'Z' | 'z')
            });
            return (is_ended && self.time.len() <= 4).then_some(usize::from(next == Some(&'.')));
        }
        self.days.push(number);
        (self.days.len() <= 3).then_some(usize::from(next == Some(&'-')))
    }

    fn word(&mut self, word: &str, has_number: bool) -> Option<()> {
        let start = word.get(..3).unwrap_or(word);
        if let Some(month) = MONTHS.iter().position(|month| *month == start) {
            self.month = Some(month as i64 + 1);
            return Some(());
        }
        let hours = match word {
            "am" | "pm" if !self.time.is_empty() => {
                self.afternoon = Some(word == "pm");
                return Some(());
            }
            "z" | "ut" | "utc" | "gmt" => 0,
            "edt" => -4,
            "est" | "cdt" => -5,
            "cst" | "mdt" => -6,
            "mst" | "pdt" => -7,
            "pst" => -8,
            "t" if has_number => return Some(()),
            _ => return (!has_number).then_some(()),
        };
        if has_number {
            self.zone = Some(hours * 60);
        }
        Some(())
    }

    fn date(self) -> Option<DateTime<Utc>> {
        let is_day = |number: i64| (1..=31).contains(&number);
        let part = |at: usize| self.days.get(at).copied().unwrap_or(1);
        self.days.first()?;
        let (year, month, day) = match self.month {
            Some(month) if is_day(part(0)) => (part(1), month, part(0)),
            Some(month) => (part(0), month, part(1)),
            None if is_day(part(0)) => (part(2), part(0), part(1)),
            None => (part(0), part(1), part(2)),
        };
        let year = match year {
            0..=49 => year + 2000,
            50..=99 => year + 1900,
            _ => year,
        };
        if !is_day(day) {
            return None;
        }
        // A day past the month's end is one in the next.
        let first =
            NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, u32::try_from(month).ok()?, 1)?;
        let day = first.checked_add_days(Days::new(day as u64 - 1))?;
        let time = |at: usize| self.time.get(at).copied().unwrap_or(0);
        let hour = match self.afternoon {
            Some(_) if !(1..=12).contains(&time(0)) => return None,
            Some(is_afternoon) => time(0) % 12 + if is_afternoon { 12 } else { 0 },
            None => time(0),
        };
        let part = |value: i64| u32::try_from(value).ok();
        let time = NaiveTime::from_hms_milli_opt(
            part(hour)?,
            part(time(1))?,
            part(time(2))?,
            part(time(3))?,
        )?;
        let date = day.and_time(time);
        match self.zone {
            Some(ahead) => date.and_utc().checked_sub_signed(TimeDelta::minutes(ahead)),
            None => local(date),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_read_as_v8_reads_them() {
        let read = |text: &str| published(text).unwrap_or_default();
        for (text, date) in [
            ("2026-03-04", "2026-03-04T00:00:00.000Z"),
            ("2026", "2026-01-01T00:00:00.000Z"),
            ("2026-03-04T05:06:07.89Z", "2026-03-04T05:06:07.890Z"),
            ("2026-03-04T05:06+02:00", "2026-03-04T03:06:00.000Z"),
            ("Wed, 04 Mar 2026 05:06:07 GMT", "2026-03-04T05:06:07.000Z"),
            (
                "Wed, 04 Mar 2026 05:06:07 -0500",
                "2026-03-04T10:06:07.000Z",
            ),
            ("March 4, 2026 5:06 PM EST", "2026-03-04T22:06:00.000Z"),
            ("2026-03-04 05:06:07 +0000", "2026-03-04T05:06:07.000Z"),
            ("2026-03-04 05:06:07.890 +0000", "2026-03-04T05:06:07.890Z"),
            ("2026-03-04 05:06:07.8 +0000", "2026-03-04T05:06:07.800Z"),
            (
                "2026-03-04 05:06:07.890123 +0000",
                "2026-03-04T05:06:07.890Z",
            ),
            ("2026-03-04 05:06:07 UTC", "2026-03-04T05:06:07.000Z"),
            ("3/4/26 12:00 AM Z", "2026-03-04T00:00:00.000Z"),
            ("4-Mar-2026 00:00 GMT", "2026-03-04T00:00:00.000Z"),
            (
                "Published on March 4, 2026 1:00 UTC",
                "2026-03-04T01:00:00.000Z",
            ),
            ("Feb 30 2026 0:00 UTC", "2026-03-02T00:00:00.000Z"),
        ] {
            assert_eq!(read(text), date, "{text}");
        }
        for text in [
            "",
            "yesterday",
            "March 4th, 2026",
            "13/45/2026",
            "2026-13-01",
            "5 minutes ago",
        ] {
            assert_eq!(published(text), None, "{text}");
        }
    }
}
