//! Calendar dates are Asia/Karachi (SPEC §0). Pakistan Standard Time is UTC+5 all
//! year (no daylight saving), so a fixed offset is exact.

use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

/// UTC+05:00.
pub const KARACHI: UtcOffset = match UtcOffset::from_hms(5, 0, 0) {
    Ok(offset) => offset,
    Err(_) => UtcOffset::UTC,
};

/// The Asia/Karachi calendar date at instant `at`.
pub fn karachi_date(at: OffsetDateTime) -> Date {
    at.to_offset(KARACHI).date()
}

/// `5 Jan 2027`: the Asia/Karachi date at `at`, for emails and notifications.
pub fn display_karachi_date(at: OffsetDateTime) -> String {
    display_date(karachi_date(at))
}

/// `5 Jan 2027`: a calendar date (`deadline`, `payment_due`) for emails and
/// notifications.
pub fn display_date(date: Date) -> String {
    let month = date.month().to_string();
    format!(
        "{} {} {}",
        date.day(),
        month.get(..3).unwrap_or(&month),
        date.year()
    )
}

/// The first days of the `count` calendar months ending with `today`'s month, oldest
/// first (e.g. the last 6 months for an earnings chart).
pub fn recent_month_starts(today: Date, count: u8) -> Vec<Date> {
    let mut starts = Vec::with_capacity(usize::from(count));
    let (mut year, mut month) = (today.year(), today.month());
    for _ in 0..count {
        if let Ok(start) = Date::from_calendar_date(year, month, 1) {
            starts.push(start);
        }
        if month == Month::January {
            year -= 1;
        }
        month = month.previous();
    }
    starts.reverse();
    starts
}

/// `2026-12`: a month key.
pub fn month_key(date: Date) -> String {
    format!("{:04}-{:02}", date.year(), u8::from(date.month()))
}

/// Midnight starting `date` in Asia/Karachi, as an instant.
pub fn karachi_midnight(date: Date) -> OffsetDateTime {
    PrimitiveDateTime::new(date, Time::MIDNIGHT).assume_offset(KARACHI)
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    #[test]
    fn karachi_is_five_hours_ahead() {
        assert_eq!(
            karachi_date(datetime!(2026-12-01 18:59 UTC)),
            date!(2026 - 12 - 01)
        );
        assert_eq!(
            karachi_date(datetime!(2026-12-01 19:00 UTC)),
            date!(2026 - 12 - 02)
        );
        assert_eq!(KARACHI.whole_hours(), 5);
    }

    #[test]
    fn display_dates_are_karachi_dates() {
        assert_eq!(
            display_karachi_date(datetime!(2027-01-04 19:30 UTC)),
            "5 Jan 2027"
        );
        assert_eq!(
            display_karachi_date(datetime!(2026-12-02 10:00 UTC)),
            "2 Dec 2026"
        );
        assert_eq!(display_date(date!(2026 - 12 - 30)), "30 Dec 2026");
    }

    #[test]
    fn recent_months_cross_the_year() {
        let starts = recent_month_starts(date!(2027 - 02 - 17), 6);
        let keys: Vec<String> = starts.iter().map(|d| month_key(*d)).collect();
        assert_eq!(
            keys,
            [
                "2026-09", "2026-10", "2026-11", "2026-12", "2027-01", "2027-02"
            ]
        );
        assert_eq!(starts[0], date!(2026 - 09 - 01));
        assert_eq!(
            recent_month_starts(date!(2026 - 12 - 02), 1),
            [date!(2026 - 12 - 01)]
        );
        assert_eq!(
            karachi_midnight(date!(2026 - 12 - 01)),
            datetime!(2026-11-30 19:00 UTC)
        );
    }
}
