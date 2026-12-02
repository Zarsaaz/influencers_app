//! Offers (SPEC §3, §4): what a brand sends a creator with `POST /deals`.
//!
//! [`OfferInput::validate`] checks every field at once and reports all problems with
//! the request's field names (e.g. `deliverables[1].count`):
//!
//! - `creator_username`: an Instagram username (a leading `@` is ignored);
//! - `title` 3-120 characters (single line), `brief` 1-4000 (multi-line);
//! - `deliverables`: 1-10 items `{kind: reel|story|post|carousel, count: 1-10, notes?: ≤200}`;
//! - `compensation`: `paid` | `barter` | `paid_plus_product`; `amount_paisa` (1 to
//!   10,000,000) for the paid kinds and absent for barter; `product_details` (≤500)
//!   required for barter and paid + product, not allowed for paid;
//! - `deadline`: a date from tomorrow (Asia/Karachi) up to 180 days ahead;
//! - `payment_due`: on or after the deadline, at most 90 days after it.

use serde::{Deserialize, Serialize};
use time::{Date, Duration, Month};

use crate::money::Paisa;
use crate::text::{
    CONTROL_CHARS_MESSAGE, has_control_chars, normalize_multi_line, normalize_single_line,
};
use crate::validation::ValidationErrors;

pub const TITLE_MIN_LEN: usize = 3;
pub const TITLE_MAX_LEN: usize = 120;
pub const BRIEF_MAX_LEN: usize = 4000;
pub const MAX_DELIVERABLES: usize = 10;
pub const MAX_DELIVERABLE_COUNT: i64 = 10;
pub const NOTES_MAX_LEN: usize = 200;
pub const PRODUCT_DETAILS_MAX_LEN: usize = 500;
/// Highest cash amount of an offer: Rs 100,000.
pub const MAX_AMOUNT: Paisa = Paisa::new(10_000_000);
/// The deadline may be at most this many days ahead.
pub const MAX_DEADLINE_DAYS: i64 = 180;
/// Payment may be due at most this many days after the deadline.
pub const MAX_PAYMENT_DAYS_AFTER_DEADLINE: i64 = 90;

/// How the creator is paid (`deals.compensation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Compensation {
    /// Cash only.
    Paid,
    /// Product only (no cash).
    Barter,
    /// Cash plus a product.
    PaidPlusProduct,
}

impl Compensation {
    pub const ALL: [Self; 3] = [Self::Paid, Self::Barter, Self::PaidPlusProduct];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Paid => "paid",
            Self::Barter => "barter",
            Self::PaidPlusProduct => "paid_plus_product",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == raw)
    }

    /// Whether the creator gets cash (`amount_paisa` required).
    pub const fn has_cash(self) -> bool {
        matches!(self, Self::Paid | Self::PaidPlusProduct)
    }

    /// Whether the creator gets a product (`product_details` required).
    pub const fn has_product(self) -> bool {
        matches!(self, Self::Barter | Self::PaidPlusProduct)
    }
}

/// A deliverable kind (keys of `GET /options` `deliverable_kinds`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum DeliverableKind {
    Reel,
    Story,
    Post,
    Carousel,
}

impl DeliverableKind {
    pub const ALL: [Self; 4] = [Self::Reel, Self::Story, Self::Post, Self::Carousel];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reel => "reel",
            Self::Story => "story",
            Self::Post => "post",
            Self::Carousel => "carousel",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == raw)
    }
}

/// One deliverable as stored in `deals.deliverables` (jsonb) and returned by the API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Deliverable {
    pub kind: DeliverableKind,
    /// 1-10.
    #[cfg_attr(feature = "openapi", schema(minimum = 1, maximum = 10, example = 2))]
    pub count: u8,
    /// Up to 200 characters.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    #[serde(default)]
    pub notes: Option<String>,
}

/// One deliverable as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeliverableInput {
    pub kind: Option<String>,
    pub count: Option<i64>,
    pub notes: Option<String>,
}

/// `POST /deals` as received (every field optional so all problems are reported).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OfferInput {
    pub creator_username: Option<String>,
    pub title: Option<String>,
    pub brief: Option<String>,
    pub deliverables: Option<Vec<DeliverableInput>>,
    pub compensation: Option<String>,
    pub amount_paisa: Option<i64>,
    pub product_details: Option<String>,
    pub deadline: Option<String>,
    pub payment_due: Option<String>,
}

/// A valid offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Lowercase, without `@`.
    pub creator_username: String,
    pub title: String,
    pub brief: String,
    pub deliverables: Vec<Deliverable>,
    pub compensation: Compensation,
    /// Set exactly when the compensation includes cash.
    pub amount: Option<Paisa>,
    /// Set exactly when the compensation includes a product.
    pub product_details: Option<String>,
    pub deadline: Date,
    pub payment_due: Date,
}

impl OfferInput {
    /// Validates every field; `today` is the current Asia/Karachi date.
    pub fn validate(self, today: Date) -> Result<Offer, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let e = &mut errors;

        let creator_username = take(
            e,
            "creator_username",
            parse_username(self.creator_username.as_deref()),
        );
        let title = take(e, "title", parse_title(self.title.as_deref()));
        let brief = take(e, "brief", parse_brief(self.brief.as_deref()));
        let compensation = take(
            e,
            "compensation",
            parse_compensation(self.compensation.as_deref()),
        );
        let amount = match compensation {
            Some(compensation) => take(
                e,
                "amount_paisa",
                parse_amount(compensation, self.amount_paisa),
            ),
            None => None,
        };
        let product_details = match compensation {
            Some(compensation) => take(
                e,
                "product_details",
                parse_product_details(compensation, self.product_details.as_deref()),
            ),
            None => None,
        };
        let deadline = take(
            e,
            "deadline",
            parse_deadline(self.deadline.as_deref(), today),
        );
        let payment_due = take(
            e,
            "payment_due",
            parse_payment_due(self.payment_due.as_deref(), deadline),
        );
        let deliverables = parse_deliverables(self.deliverables, &mut errors);

        match (
            creator_username,
            title,
            brief,
            deliverables,
            compensation,
            amount,
            product_details,
            deadline,
            payment_due,
        ) {
            (
                Some(creator_username),
                Some(title),
                Some(brief),
                Some(deliverables),
                Some(compensation),
                Some(amount),
                Some(product_details),
                Some(deadline),
                Some(payment_due),
            ) if errors.is_empty() => Ok(Offer {
                creator_username,
                title,
                brief,
                deliverables,
                compensation,
                amount,
                product_details,
                deadline,
                payment_due,
            }),
            _ => Err(errors),
        }
    }
}

/// `Some(value)`, or `None` after recording the error under `field`.
fn take<T>(errors: &mut ValidationErrors, field: &str, result: Result<T, String>) -> Option<T> {
    result.map_err(|message| errors.push(field, message)).ok()
}

pub(crate) fn parse_compensation(raw: Option<&str>) -> Result<Compensation, String> {
    let raw = raw
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .ok_or_else(|| "Choose how the creator is paid.".to_owned())?;
    Compensation::parse(raw).ok_or_else(|| "Choose paid, barter or paid_plus_product.".to_owned())
}

/// An Instagram username: a leading `@` and surrounding spaces are ignored, letters are
/// lowercased; 1-30 of `a-z 0-9 . _`.
pub fn parse_username(raw: Option<&str>) -> Result<String, String> {
    let raw = raw.map(str::trim).unwrap_or_default();
    let username = raw.strip_prefix('@').unwrap_or(raw).to_ascii_lowercase();
    if username.is_empty() {
        return Err("Choose a creator.".to_owned());
    }
    let valid = username.len() <= 30
        && username
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_');
    if valid {
        Ok(username)
    } else {
        Err("Enter a valid Instagram username.".to_owned())
    }
}

fn parse_title(raw: Option<&str>) -> Result<String, String> {
    let Some(title) = raw.and_then(normalize_single_line) else {
        return Err("Give the offer a title.".to_owned());
    };
    if has_control_chars(&title) {
        return Err(CONTROL_CHARS_MESSAGE.to_owned());
    }
    let len = title.chars().count();
    if len < TITLE_MIN_LEN {
        Err(format!("Must be at least {TITLE_MIN_LEN} characters."))
    } else if len > TITLE_MAX_LEN {
        Err(format!("Must be at most {TITLE_MAX_LEN} characters."))
    } else {
        Ok(title)
    }
}

fn parse_brief(raw: Option<&str>) -> Result<String, String> {
    let Some(brief) = raw.map(normalize_multi_line).transpose()?.flatten() else {
        return Err("Describe what you want the creator to make.".to_owned());
    };
    if brief.chars().count() > BRIEF_MAX_LEN {
        return Err(format!("Must be at most {BRIEF_MAX_LEN} characters."));
    }
    Ok(brief)
}

fn parse_amount(compensation: Compensation, raw: Option<i64>) -> Result<Option<Paisa>, String> {
    match (compensation.has_cash(), raw) {
        (false, None) => Ok(None),
        (false, Some(_)) => Err("Barter offers have no cash amount.".to_owned()),
        (true, None) => Err("Enter the amount you will pay.".to_owned()),
        (true, Some(paisa)) => {
            let amount = Paisa::new(paisa);
            if amount <= Paisa::ZERO {
                Err("Enter an amount above zero.".to_owned())
            } else if amount > MAX_AMOUNT {
                Err(format!("Must be at most {MAX_AMOUNT}."))
            } else {
                Ok(Some(amount))
            }
        }
    }
}

fn parse_product_details(
    compensation: Compensation,
    raw: Option<&str>,
) -> Result<Option<String>, String> {
    let details = raw.map(normalize_multi_line).transpose()?.flatten();
    match (compensation.has_product(), details) {
        (false, None) => Ok(None),
        (false, Some(_)) => {
            Err("Only barter and paid + product offers include a product.".to_owned())
        }
        (true, None) => Err("Describe the product the creator gets.".to_owned()),
        (true, Some(details)) if details.chars().count() > PRODUCT_DETAILS_MAX_LEN => Err(format!(
            "Must be at most {PRODUCT_DETAILS_MAX_LEN} characters."
        )),
        (true, Some(details)) => Ok(Some(details)),
    }
}

/// `YYYY-MM-DD` (a real calendar date).
pub fn parse_date(raw: &str) -> Option<Date> {
    let mut parts = raw.trim().split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some()
        || year.len() != 4
        || month.len() != 2
        || day.len() != 2
        || ![year, month, day]
            .iter()
            .all(|part| part.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let month = Month::try_from(month.parse::<u8>().ok()?).ok()?;
    Date::from_calendar_date(year.parse().ok()?, month, day.parse().ok()?).ok()
}

pub(crate) fn parse_deadline(raw: Option<&str>, today: Date) -> Result<Date, String> {
    let raw = raw
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .ok_or_else(|| "Choose a deadline.".to_owned())?;
    let deadline = parse_date(raw).ok_or_else(|| "Use a date like 2027-01-31.".to_owned())?;
    if deadline <= today {
        Err("The deadline must be tomorrow or later.".to_owned())
    } else if deadline > today + Duration::days(MAX_DEADLINE_DAYS) {
        Err(format!(
            "The deadline can be at most {MAX_DEADLINE_DAYS} days away."
        ))
    } else {
        Ok(deadline)
    }
}

fn parse_payment_due(raw: Option<&str>, deadline: Option<Date>) -> Result<Date, String> {
    let raw = raw
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .ok_or_else(|| "Choose when you will pay.".to_owned())?;
    let due = parse_date(raw).ok_or_else(|| "Use a date like 2027-01-31.".to_owned())?;
    if let Some(deadline) = deadline {
        if due < deadline {
            return Err("Payment can't be due before the deadline.".to_owned());
        }
        if due > deadline + Duration::days(MAX_PAYMENT_DAYS_AFTER_DEADLINE) {
            return Err(format!(
                "Payment must be due within {MAX_PAYMENT_DAYS_AFTER_DEADLINE} days of the deadline."
            ));
        }
    }
    Ok(due)
}

pub(crate) fn parse_deliverables(
    raw: Option<Vec<DeliverableInput>>,
    errors: &mut ValidationErrors,
) -> Option<Vec<Deliverable>> {
    let items = raw.unwrap_or_default();
    if items.is_empty() {
        errors.push("deliverables", "Add at least one deliverable.");
        return None;
    }
    if items.len() > MAX_DELIVERABLES {
        errors.push(
            "deliverables",
            format!("Add at most {MAX_DELIVERABLES} deliverables."),
        );
        return None;
    }
    let before = errors.len();
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.into_iter().enumerate() {
        let path = |name: &str| format!("deliverables[{index}].{name}");
        let kind = item
            .kind
            .as_deref()
            .map(|raw| raw.trim().to_ascii_lowercase())
            .and_then(|raw| DeliverableKind::parse(&raw));
        if kind.is_none() {
            errors.push(path("kind"), "Choose reel, story, post or carousel.");
        }
        let count = match item.count {
            None => {
                errors.push(path("count"), "Enter how many.");
                None
            }
            Some(count) if !(1..=MAX_DELIVERABLE_COUNT).contains(&count) => {
                errors.push(
                    path("count"),
                    format!("Must be between 1 and {MAX_DELIVERABLE_COUNT}."),
                );
                None
            }
            Some(count) => u8::try_from(count).ok(),
        };
        let notes = match item.notes.as_deref().and_then(normalize_single_line) {
            Some(notes) if has_control_chars(&notes) => {
                errors.push(path("notes"), CONTROL_CHARS_MESSAGE);
                None
            }
            Some(notes) if notes.chars().count() > NOTES_MAX_LEN => {
                errors.push(
                    path("notes"),
                    format!("Must be at most {NOTES_MAX_LEN} characters."),
                );
                None
            }
            notes => notes,
        };
        if let (Some(kind), Some(count)) = (kind, count) {
            out.push(Deliverable { kind, count, notes });
        }
    }
    (errors.len() == before).then_some(out)
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const TODAY: Date = date!(2026 - 12 - 02);

    fn valid() -> OfferInput {
        OfferInput {
            creator_username: Some(" @Ayesha.Threads ".into()),
            title: Some("  Winter   lawn launch ".into()),
            brief: Some("Show the new prints.\r\n\r\n\r\nTag @noorthreads.".into()),
            deliverables: Some(vec![
                DeliverableInput {
                    kind: Some("Reel".into()),
                    count: Some(1),
                    notes: Some("  30-60 seconds ".into()),
                },
                DeliverableInput {
                    kind: Some("story".into()),
                    count: Some(3),
                    notes: Some("   ".into()),
                },
            ]),
            compensation: Some("paid".into()),
            amount_paisa: Some(2_500_000),
            product_details: Some("  ".into()),
            deadline: Some("2026-12-20".into()),
            payment_due: Some("2026-12-30".into()),
        }
    }

    fn errors_of(input: OfferInput) -> ValidationErrors {
        input.validate(TODAY).expect_err("invalid")
    }

    #[test]
    fn a_valid_offer_is_normalized() {
        let offer = valid().validate(TODAY).unwrap();
        assert_eq!(offer.creator_username, "ayesha.threads");
        assert_eq!(offer.title, "Winter lawn launch");
        assert_eq!(offer.brief, "Show the new prints.\n\nTag @noorthreads.");
        assert_eq!(
            offer.deliverables,
            [
                Deliverable {
                    kind: DeliverableKind::Reel,
                    count: 1,
                    notes: Some("30-60 seconds".into())
                },
                Deliverable {
                    kind: DeliverableKind::Story,
                    count: 3,
                    notes: None
                },
            ]
        );
        assert_eq!(offer.compensation, Compensation::Paid);
        assert_eq!(offer.amount, Some(Paisa::new(2_500_000)));
        assert_eq!(offer.product_details, None);
        assert_eq!(offer.deadline, date!(2026 - 12 - 20));
        assert_eq!(offer.payment_due, date!(2026 - 12 - 30));
    }

    #[test]
    fn an_empty_body_reports_every_required_field() {
        let errors = errors_of(OfferInput::default());
        for field in [
            "creator_username",
            "title",
            "brief",
            "deliverables",
            "compensation",
            "deadline",
            "payment_due",
        ] {
            assert!(errors.message_for(field).is_some(), "{field}: {errors:?}");
        }
        // Without a compensation the money fields can't be judged yet.
        assert!(errors.message_for("amount_paisa").is_none());
    }

    #[test]
    fn usernames() {
        assert_eq!(
            parse_username(Some("@Sana.Styles_9")),
            Ok("sana.styles_9".into())
        );
        assert!(parse_username(Some("@")).is_err());
        assert!(parse_username(None).is_err());
        assert!(parse_username(Some("sana styles")).is_err());
        assert!(parse_username(Some("sana-styles")).is_err());
        assert!(parse_username(Some(&"a".repeat(31))).is_err());
        assert!(parse_username(Some(&"a".repeat(30))).is_ok());
        assert!(parse_username(Some("سنا")).is_err());
    }

    #[test]
    fn title_and_brief_limits() {
        for (title, ok) in [
            ("ab", false),
            ("abc", true),
            ("  a  b ", true),
            (&"t".repeat(120), true),
            (&"t".repeat(121), false),
            ("bad\u{7}title", false),
            ("   ", false),
        ] {
            let result = OfferInput {
                title: Some(title.to_owned()),
                ..valid()
            }
            .validate(TODAY);
            assert_eq!(result.is_ok(), ok, "{title:?}");
        }
        let errors = errors_of(OfferInput {
            brief: Some("x".repeat(4001)),
            ..valid()
        });
        assert_eq!(
            errors.message_for("brief"),
            Some("Must be at most 4000 characters.")
        );
        assert!(
            OfferInput {
                brief: Some("x".repeat(4000)),
                ..valid()
            }
            .validate(TODAY)
            .is_ok()
        );
        assert!(
            errors_of(OfferInput {
                brief: Some("a\u{0}b".into()),
                ..valid()
            })
            .message_for("brief")
            .is_some()
        );
        assert!(
            errors_of(OfferInput {
                brief: Some(" \n ".into()),
                ..valid()
            })
            .message_for("brief")
            .is_some()
        );
    }

    #[test]
    fn deliverable_rules() {
        let with = |items: Vec<DeliverableInput>| OfferInput {
            deliverables: Some(items),
            ..valid()
        };
        let item = |kind: &str, count: i64| DeliverableInput {
            kind: Some(kind.into()),
            count: Some(count),
            notes: None,
        };
        assert_eq!(
            errors_of(with(vec![])).message_for("deliverables"),
            Some("Add at least one deliverable.")
        );
        assert!(
            errors_of(with(vec![item("reel", 1); 11]))
                .message_for("deliverables")
                .is_some()
        );
        assert!(with(vec![item("carousel", 10); 10]).validate(TODAY).is_ok());
        let errors = errors_of(with(vec![
            item("reel", 1),
            item("tiktok", 0),
            DeliverableInput {
                kind: Some("post".into()),
                count: None,
                notes: Some("n".repeat(201)),
            },
            item("story", 11),
        ]));
        assert!(errors.message_for("deliverables[1].kind").is_some());
        assert!(errors.message_for("deliverables[1].count").is_some());
        assert!(errors.message_for("deliverables[2].count").is_some());
        assert!(errors.message_for("deliverables[2].notes").is_some());
        assert!(errors.message_for("deliverables[3].count").is_some());
        assert!(errors.message_for("deliverables[0].kind").is_none());
        assert!(
            with(vec![DeliverableInput {
                notes: Some("n".repeat(200)),
                ..item("post", 1)
            }])
            .validate(TODAY)
            .is_ok()
        );
    }

    #[test]
    fn compensation_rules() {
        // Paid: an amount, no product.
        let errors = errors_of(OfferInput {
            amount_paisa: None,
            ..valid()
        });
        assert!(errors.message_for("amount_paisa").is_some());
        for bad in [0, -5, 10_000_001] {
            assert!(
                errors_of(OfferInput {
                    amount_paisa: Some(bad),
                    ..valid()
                })
                .message_for("amount_paisa")
                .is_some(),
                "{bad}"
            );
        }
        assert!(
            OfferInput {
                amount_paisa: Some(10_000_000),
                ..valid()
            }
            .validate(TODAY)
            .is_ok()
        );
        assert!(
            errors_of(OfferInput {
                product_details: Some("A lawn suit".into()),
                ..valid()
            })
            .message_for("product_details")
            .is_some()
        );
        assert!(
            errors_of(OfferInput {
                compensation: Some("cash".into()),
                ..valid()
            })
            .message_for("compensation")
            .is_some()
        );
    }

    #[test]
    fn barter_and_paid_plus_product_rules() {
        // Barter: a product, no amount.
        let barter = OfferInput {
            compensation: Some("barter".into()),
            amount_paisa: None,
            product_details: Some("  Two lawn suits\nworth Rs 12,000 ".into()),
            ..valid()
        };
        let offer = barter.clone().validate(TODAY).unwrap();
        assert_eq!(offer.compensation, Compensation::Barter);
        assert_eq!(offer.amount, None);
        assert_eq!(
            offer.product_details.as_deref(),
            Some("Two lawn suits\nworth Rs 12,000")
        );
        assert!(
            errors_of(OfferInput {
                amount_paisa: Some(100),
                ..barter.clone()
            })
            .message_for("amount_paisa")
            .is_some()
        );
        assert!(
            errors_of(OfferInput {
                product_details: None,
                ..barter.clone()
            })
            .message_for("product_details")
            .is_some()
        );
        assert!(
            errors_of(OfferInput {
                product_details: Some("p".repeat(501)),
                ..barter.clone()
            })
            .message_for("product_details")
            .is_some()
        );

        // Paid + product: both.
        let both = OfferInput {
            compensation: Some("paid_plus_product".into()),
            product_details: Some("A lawn suit".into()),
            ..valid()
        };
        let offer = both.clone().validate(TODAY).unwrap();
        assert_eq!(offer.amount, Some(Paisa::new(2_500_000)));
        assert_eq!(offer.product_details.as_deref(), Some("A lawn suit"));
        assert!(
            errors_of(OfferInput {
                amount_paisa: None,
                ..both.clone()
            })
            .message_for("amount_paisa")
            .is_some()
        );
        assert!(
            errors_of(OfferInput {
                product_details: None,
                ..both
            })
            .message_for("product_details")
            .is_some()
        );
    }

    #[test]
    fn date_rules() {
        let dated = |deadline: &str, due: &str| OfferInput {
            deadline: Some(deadline.into()),
            payment_due: Some(due.into()),
            ..valid()
        };
        // Tomorrow is the earliest deadline; 180 days ahead the latest.
        assert!(dated("2026-12-03", "2026-12-03").validate(TODAY).is_ok());
        assert!(
            errors_of(dated("2026-12-02", "2026-12-10"))
                .message_for("deadline")
                .is_some()
        );
        assert!(
            errors_of(dated("2026-11-30", "2026-12-10"))
                .message_for("deadline")
                .is_some()
        );
        let latest = TODAY + Duration::days(180);
        assert!(
            dated(&latest.to_string(), &latest.to_string())
                .validate(TODAY)
                .is_ok()
        );
        let too_far = TODAY + Duration::days(181);
        assert!(
            errors_of(dated(&too_far.to_string(), &too_far.to_string()))
                .message_for("deadline")
                .is_some()
        );
        // Payment: on/after the deadline, within 90 days of it.
        assert!(
            errors_of(dated("2026-12-20", "2026-12-19"))
                .message_for("payment_due")
                .is_some()
        );
        assert!(dated("2026-12-20", "2027-03-20").validate(TODAY).is_ok());
        assert!(
            errors_of(dated("2026-12-20", "2027-03-21"))
                .message_for("payment_due")
                .is_some()
        );
        // Format.
        for bad in [
            "20-12-2026",
            "2026-13-01",
            "2026-02-30",
            "2026/12/20",
            "x",
            "2026-1-05",
        ] {
            assert!(
                errors_of(dated(bad, "2027-01-10"))
                    .message_for("deadline")
                    .is_some(),
                "{bad}"
            );
        }
        // An invalid deadline still checks the payment date's own format.
        let errors = errors_of(dated("nope", "also-nope"));
        assert!(errors.message_for("payment_due").is_some());
        assert_eq!(parse_date(" 2027-01-31 "), Some(date!(2027 - 01 - 31)));
    }

    #[test]
    fn kinds_and_compensation_round_trip() {
        for kind in DeliverableKind::ALL {
            assert_eq!(DeliverableKind::parse(kind.as_str()), Some(kind));
            assert!(
                crate::catalog::DELIVERABLE_KINDS
                    .iter()
                    .any(|option| option.key == kind.as_str())
            );
        }
        for compensation in Compensation::ALL {
            assert_eq!(
                Compensation::parse(compensation.as_str()),
                Some(compensation)
            );
        }
        let stored = serde_json::to_value(Deliverable {
            kind: DeliverableKind::Carousel,
            count: 2,
            notes: None,
        })
        .unwrap();
        assert_eq!(
            stored,
            serde_json::json!({"kind": "carousel", "count": 2, "notes": null})
        );
        let back: Deliverable =
            serde_json::from_value(serde_json::json!({"kind": "reel", "count": 1})).unwrap();
        assert_eq!(back.notes, None);
    }
}
