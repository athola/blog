//! Dates as readers see them.

use crate::types::Timestamp;
use leptos::{html::time, prelude::*};

/// Renders a date, with or without its year.
pub fn component(timestamp: &Timestamp, with_year: bool) -> impl IntoView + use<> {
    time()
        .class("ui soft")
        .attr("datetime", timestamp.date().to_string())
        .child(format(timestamp, with_year))
}

/// "April 29, 2026" or "April 29". Text that is not a date is left as it is.
pub fn format(raw: &str, with_year: bool) -> String {
    match parse_iso_date(raw) {
        Some((year, month, day)) if with_year => format!("{month} {day}, {year}"),
        Some((_, month, day)) => format!("{month} {day}"),
        None => raw.to_string(),
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Splits an ISO date or timestamp into (year, month name, day without a
/// leading zero). Returns `None` for anything else.
fn parse_iso_date(raw: &str) -> Option<(&str, &'static str, &str)> {
    let date = raw.split('T').next()?;
    let [year, month, day] = date.split('-').collect::<Vec<_>>().try_into().ok()?;
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if year.len() != 4 || month.len() != 2 || !matches!(day.len(), 1 | 2) {
        return None;
    }
    if !digits(year) || !digits(day) {
        return None;
    }
    let month = MONTHS.get(month.parse::<usize>().ok()?.checked_sub(1)?)?;
    Some((year, month, day.trim_start_matches('0')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_spells_out_dates_and_keeps_other_text() {
        assert_eq!(format("2026-04-09T10:00:00Z", true), "April 9, 2026");
        assert_eq!(format("2026-12-20", false), "December 20");
        assert_eq!(format("yesterday", true), "yesterday");
    }

    #[test]
    fn parse_iso_date_accepts_dates_and_timestamps() {
        assert_eq!(parse_iso_date("2026-04-29"), Some(("2026", "April", "29")));
        assert_eq!(
            parse_iso_date("2026-12-01T12:00:00Z"),
            Some(("2026", "December", "1"))
        );
    }

    #[test]
    fn parse_iso_date_rejects_other_shapes() {
        for raw in [
            "",
            "yesterday",
            "Apr 9, 2026",
            "2026-13-01",
            "2026-00-01",
            "26-04-29",
            "2026-04-",
        ] {
            assert_eq!(parse_iso_date(raw), None, "{raw}");
        }
    }
}
