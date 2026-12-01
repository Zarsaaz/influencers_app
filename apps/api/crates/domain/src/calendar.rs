//! Calendar dates are Asia/Karachi (SPEC §0). Pakistan Standard Time is UTC+5 all
//! year (no daylight saving), so a fixed offset is exact.

use time::{Date, OffsetDateTime, UtcOffset};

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
    let date = karachi_date(at);
    let month = date.month().to_string();
    format!(
        "{} {} {}",
        date.day(),
        month.get(..3).unwrap_or(&month),
        date.year()
    )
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
    }
}
