//! DateStamp: newspaper-stamp tile with mono kicker, serif day numeral,
//! and 2px accent left rail.
//!
//! Two sizes: Featured (48px day, used for the homepage hero post) and
//! Default (32px day, used for post-list rows and archive).
//!
//! Pattern borrowed from blog.fsck.com (see docs/design-decisions.md and
//! docs/specification.md §5.3).

use leptos::{
    html::{div, span},
    prelude::*,
};

/// Size variant for the date-stamp tile. Affects the day numeral size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateStampSize {
    /// Largest variant, for the home page featured post.
    Featured,
    /// Default, for post-list rows on home and archive.
    Default,
}

impl DateStampSize {
    fn day_class(self) -> &'static str {
        match self {
            DateStampSize::Featured => {
                "font-display text-5xl font-medium leading-none tracking-tight text-ink"
            }
            DateStampSize::Default => {
                "font-display text-3xl font-medium leading-none tracking-tight text-ink"
            }
        }
    }

    fn kicker_class(self) -> &'static str {
        match self {
            DateStampSize::Featured => "font-mono text-xs uppercase tracking-[0.08em] text-ink-3",
            DateStampSize::Default => {
                "font-mono text-[11px] uppercase tracking-[0.08em] text-ink-3"
            }
        }
    }
}

/// Render a date-stamp tile.
///
/// `kicker` is the mono uppercase prefix (e.g. "MOST RECENT", "APR" for
/// month-only stamps). `day` is the day numeral. `year_or_meta` is small
/// secondary text below the day (e.g. "2026" or a relative time).
pub fn component(
    kicker: String,
    day: String,
    year_or_meta: String,
    size: DateStampSize,
) -> impl IntoView {
    div()
        .class("border-l-2 border-accent pl-4 flex flex-col gap-1 select-none")
        .child((
            span().class(size.kicker_class()).child(kicker),
            span().class(size.day_class()).child(day),
            span()
                .class("font-mono text-[10px] uppercase tracking-[0.08em] text-ink-4")
                .child(year_or_meta),
        ))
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
pub fn parse_iso_date(raw: &str) -> Option<(&str, &'static str, &str)> {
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
