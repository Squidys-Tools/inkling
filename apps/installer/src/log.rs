//! Lines in setup's own log, `%TEMP%\inkling-setup.log`, which apps/setup also writes. Like
//! there, a line holds what happened and Windows error numbers, never a path.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 256 * 1024;

pub fn info(event: &str) {
    write(event);
}

pub fn error(event: &str, error: &io::Error) {
    match error.raw_os_error() {
        Some(code) => write(&format!("{event}  error={:?}  code={code}", error.kind())),
        None => write(&format!("{event}  error={:?}", error.kind())),
    }
}

fn write(event: &str) {
    // The setup window gives NSIS a temp folder of its own, so it says where its log is.
    let path = env::var_os("INKLING_SETUP_LOG")
        .map_or_else(|| env::temp_dir().join("inkling-setup.log"), PathBuf::from);
    let full = fs::metadata(&path).is_ok_and(|info| info.len() >= MAX_BYTES);
    let mut options = OpenOptions::new();
    options.create(true).write(true);
    if full {
        options.truncate(true);
    } else {
        options.append(true);
    }
    let Ok(mut file) = options.open(path) else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    let _ = writeln!(file, "{}  {event}", timestamp(now));
}

fn timestamp(seconds: u64) -> String {
    let (days, time) = (seconds / 86_400, seconds % 86_400);
    // Civil date from days since 1970, counted in years that start in March.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        time / 3_600,
        time / 60 % 60,
        time % 60
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn times_read_as_dates() {
        assert_eq!(super::timestamp(0), "1970-01-01 00:00:00Z");
        assert_eq!(super::timestamp(951_827_696), "2000-02-29 12:34:56Z");
        assert_eq!(super::timestamp(1_798_001_999), "2026-12-23 04:59:59Z");
    }
}
