//! Reviews and ratings (SPEC §4 "Chat and reviews"): once a deal is `completed`, each
//! side may rate the other once (1-5 stars, an optional comment). A party's rating is
//! the average of the reviews it received.

use serde::Serialize;

use crate::ValidationErrors;
use crate::text::normalize_multi_line;

pub const MIN_RATING: i64 = 1;
pub const MAX_RATING: i64 = 5;
pub const COMMENT_MAX_LEN: usize = 500;

/// `POST /deals/{id}/review` as received.
#[derive(Debug, Clone, Default)]
pub struct ReviewInput {
    pub rating: Option<i64>,
    pub comment: Option<String>,
}

/// A validated review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReview {
    /// 1-5.
    pub rating: i16,
    /// Multi-line, at most 500 characters; blank is `None`.
    pub comment: Option<String>,
}

impl ReviewInput {
    /// 422 with field errors for a missing or out-of-range `rating` and a too long or
    /// invalid `comment`.
    pub fn validate(self) -> Result<NewReview, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let rating = match self.rating {
            Some(rating) if (MIN_RATING..=MAX_RATING).contains(&rating) => {
                i16::try_from(rating).ok()
            }
            _ => {
                errors.push("rating", "Give a rating from 1 to 5 stars.");
                None
            }
        };
        let comment = match self.comment.as_deref().map(normalize_multi_line) {
            None | Some(Ok(None)) => None,
            Some(Ok(Some(comment))) if comment.chars().count() > COMMENT_MAX_LEN => {
                errors.push(
                    "comment",
                    format!("Must be at most {COMMENT_MAX_LEN} characters."),
                );
                None
            }
            Some(Ok(Some(comment))) => Some(comment),
            Some(Err(message)) => {
                errors.push("comment", message);
                None
            }
        };
        match rating {
            Some(rating) if errors.is_empty() => Ok(NewReview { rating, comment }),
            _ => Err(errors),
        }
    }
}

/// A party's rating from the reviews it received.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Rating {
    /// Average stars, rounded to one decimal (e.g. `4.7`); `null` without reviews.
    #[cfg_attr(feature = "openapi", schema(required = true, example = 4.7))]
    pub average: Option<f64>,
    /// Reviews received.
    pub count: u32,
}

impl Rating {
    pub const NONE: Self = Self {
        average: None,
        count: 0,
    };

    /// From the number of reviews and the sum of their stars (each 1-5). The average is
    /// rounded half up to one decimal with integer math.
    pub fn from_totals(count: i64, sum: i64) -> Self {
        let Ok(count) = u32::try_from(count) else {
            return Self::NONE;
        };
        if count == 0 {
            return Self::NONE;
        }
        let sum = sum.clamp(i64::from(count), i64::from(count) * MAX_RATING);
        // Tenths of a star, rounded half up: (sum * 10 / count) + 0.5.
        let tenths = (sum * 20 + i64::from(count)) / (2 * i64::from(count));
        let tenths = u32::try_from(tenths.clamp(10, 50)).unwrap_or(50);
        Self {
            average: Some(f64::from(tenths) / 10.0),
            count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(rating: Option<i64>, comment: Option<&str>) -> ReviewInput {
        ReviewInput {
            rating,
            comment: comment.map(str::to_owned),
        }
    }

    #[test]
    fn reviews_are_validated() {
        assert_eq!(
            input(
                Some(5),
                Some("  Great   to work with!\r\n\r\n\r\nPaid fast. ")
            )
            .validate()
            .unwrap(),
            NewReview {
                rating: 5,
                comment: Some("Great to work with!\n\nPaid fast.".to_owned())
            }
        );
        assert_eq!(
            input(Some(1), Some("   ")).validate().unwrap(),
            NewReview {
                rating: 1,
                comment: None
            }
        );
        assert_eq!(input(Some(3), None).validate().unwrap().comment, None);
        for rating in [None, Some(0), Some(6), Some(-1), Some(i64::MAX)] {
            let errors = input(rating, None).validate().expect_err("bad rating");
            assert!(errors.message_for("rating").is_some(), "{rating:?}");
        }
        let errors = input(Some(4), Some(&"x".repeat(501)))
            .validate()
            .expect_err("long comment");
        assert!(errors.message_for("comment").is_some());
        assert!(input(Some(4), Some(&"x".repeat(500))).validate().is_ok());
        assert!(input(Some(4), Some("bad\u{0}char")).validate().is_err());
        // Both problems are reported together.
        assert_eq!(
            input(Some(9), Some(&"x".repeat(501)))
                .validate()
                .expect_err("two errors")
                .len(),
            2
        );
    }

    #[test]
    fn ratings_round_to_one_decimal() {
        assert_eq!(Rating::from_totals(0, 0), Rating::NONE);
        assert_eq!(
            Rating::from_totals(1, 5),
            Rating {
                average: Some(5.0),
                count: 1
            }
        );
        // 14 / 3 = 4.67 -> 4.7; 9 / 2 = 4.5; 13 / 3 = 4.33 -> 4.3; 7 / 4 = 1.75 -> 1.8.
        assert_eq!(Rating::from_totals(3, 14).average, Some(4.7));
        assert_eq!(Rating::from_totals(2, 9).average, Some(4.5));
        assert_eq!(Rating::from_totals(3, 13).average, Some(4.3));
        assert_eq!(Rating::from_totals(4, 7).average, Some(1.8));
        assert_eq!(Rating::from_totals(-1, 3), Rating::NONE);
        assert_eq!(
            serde_json::to_value(Rating::from_totals(2, 9)).unwrap(),
            serde_json::json!({"average": 4.5, "count": 2})
        );
        assert_eq!(
            serde_json::to_value(Rating::NONE).unwrap(),
            serde_json::json!({"average": null, "count": 0})
        );
    }
}
