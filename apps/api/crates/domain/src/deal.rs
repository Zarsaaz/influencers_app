//! The deal state machine (SPEC §4): statuses, actions, who may act, and what each
//! transition does besides changing the status (Spark refund, timestamps, chat).
//!
//! [`transition`] is the whole "Who can act" table as one pure function, so the API,
//! the expiry job and admin tools all apply the same rules:
//!
//! | Action | Actor | From | To |
//! |---|---|---|---|
//! | accept | creator | offered | accepted |
//! | decline | creator | offered | declined (refund) |
//! | withdraw | brand | offered | withdrawn (refund) |
//! | expire | system (72h job) | offered | expired (refund) |
//! | cancel | brand | accepted | cancelled |
//! | submit | creator | accepted | submitted |
//! | request-revision | brand | submitted | accepted |
//! | approve | brand | submitted | approved |
//! | mark-paid | brand | approved | paid |
//! | confirm-payment | creator | paid | completed |
//! | dispute | brand or creator | accepted, submitted, approved, paid | disputed |
//! | resolve | admin | disputed | completed or cancelled |

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::text::{
    CONTROL_CHARS_MESSAGE, has_control_chars, normalize_multi_line, normalize_single_line,
};

/// `deals.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DealStatus {
    /// Sent by the brand, waiting for the creator (expires after 72h).
    Offered,
    Accepted,
    Submitted,
    Approved,
    Paid,
    Completed,
    Declined,
    Withdrawn,
    Cancelled,
    Expired,
    Disputed,
}

impl DealStatus {
    pub const ALL: [Self; 11] = [
        Self::Offered,
        Self::Accepted,
        Self::Submitted,
        Self::Approved,
        Self::Paid,
        Self::Completed,
        Self::Declined,
        Self::Withdrawn,
        Self::Cancelled,
        Self::Expired,
        Self::Disputed,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Offered => "offered",
            Self::Accepted => "accepted",
            Self::Submitted => "submitted",
            Self::Approved => "approved",
            Self::Paid => "paid",
            Self::Completed => "completed",
            Self::Declined => "declined",
            Self::Withdrawn => "withdrawn",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
            Self::Disputed => "disputed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }

    /// No further transitions (the deal is closed).
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Declined | Self::Withdrawn | Self::Cancelled | Self::Expired
        )
    }

    /// The deal list tab of this status.
    pub const fn tab(self) -> DealTab {
        match self {
            Self::Offered => DealTab::Offers,
            Self::Accepted | Self::Submitted | Self::Approved | Self::Paid | Self::Disputed => {
                DealTab::Active
            }
            Self::Completed
            | Self::Declined
            | Self::Withdrawn
            | Self::Expired
            | Self::Cancelled => DealTab::Closed,
        }
    }

    /// The deal room's chat in this status.
    pub const fn chat(self) -> ChatState {
        match self {
            Self::Offered | Self::Declined | Self::Withdrawn | Self::Expired => ChatState {
                open: false,
                read_only: false,
            },
            Self::Accepted | Self::Submitted | Self::Approved | Self::Paid => ChatState {
                open: true,
                read_only: false,
            },
            Self::Completed | Self::Cancelled | Self::Disputed => ChatState {
                open: true,
                read_only: true,
            },
        }
    }
}

/// The deal list tab a status belongs to (`GET /deals/counts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DealTab {
    /// `offered`.
    Offers,
    /// In progress: `accepted`, `submitted`, `approved`, `paid`, `disputed`.
    Active,
    /// Finished: `completed`, `declined`, `withdrawn`, `expired`, `cancelled`.
    Closed,
}

impl DealTab {
    pub const ALL: [Self; 3] = [Self::Offers, Self::Active, Self::Closed];

    /// The statuses in this tab (as stored).
    pub fn statuses(self) -> Vec<&'static str> {
        DealStatus::ALL
            .into_iter()
            .filter(|status| status.tab() == self)
            .map(DealStatus::as_str)
            .collect()
    }
}

/// Chat availability (SPEC §4 "Chat and reviews"): open from `accepted` onwards,
/// read-only after `completed`, `cancelled` or `disputed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ChatState {
    /// The deal has a chat (it was accepted at some point); messages can be read.
    pub open: bool,
    /// No new messages can be posted.
    pub read_only: bool,
}

impl ChatState {
    /// Whether a participant may post a message now.
    pub const fn can_post(self) -> bool {
        self.open && !self.read_only
    }
}

/// Who performs an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Actor {
    Brand,
    Creator,
    Admin,
    /// Background jobs (the 72h offer expiry).
    System,
}

/// Something that moves a deal to another status. Serialized as the URL segment of its
/// endpoint (`POST /deals/{id}/{action}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "kebab-case")]
pub enum DealAction {
    Accept,
    Decline,
    Withdraw,
    Cancel,
    Submit,
    RequestRevision,
    Approve,
    MarkPaid,
    ConfirmPayment,
    Dispute,
    /// The `expire_offers` job (72h after the offer).
    Expire,
    /// Admin closes a dispute as completed.
    ResolveCompleted,
    /// Admin closes a dispute as cancelled.
    ResolveCancelled,
}

impl DealAction {
    pub const ALL: [Self; 13] = [
        Self::Accept,
        Self::Decline,
        Self::Withdraw,
        Self::Cancel,
        Self::Submit,
        Self::RequestRevision,
        Self::Approve,
        Self::MarkPaid,
        Self::ConfirmPayment,
        Self::Dispute,
        Self::Expire,
        Self::ResolveCompleted,
        Self::ResolveCancelled,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Decline => "decline",
            Self::Withdraw => "withdraw",
            Self::Cancel => "cancel",
            Self::Submit => "submit",
            Self::RequestRevision => "request-revision",
            Self::Approve => "approve",
            Self::MarkPaid => "mark-paid",
            Self::ConfirmPayment => "confirm-payment",
            Self::Dispute => "dispute",
            Self::Expire => "expire",
            Self::ResolveCompleted => "resolve-completed",
            Self::ResolveCancelled => "resolve-cancelled",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.as_str() == raw)
    }

    /// The row of the transition table for this action.
    pub const fn rule(self) -> Rule {
        use DealStatus as S;
        const PARTIES: &[Actor] = &[Actor::Brand, Actor::Creator];
        let (actors, from, to, effects): (&[Actor], &[DealStatus], DealStatus, Effects) = match self
        {
            Self::Accept => (
                &[Actor::Creator],
                &[S::Offered],
                S::Accepted,
                Effects::milestone(Milestone::Accepted),
            ),
            Self::Decline => (
                &[Actor::Creator],
                &[S::Offered],
                S::Declined,
                Effects::CLOSE_WITH_REFUND,
            ),
            Self::Withdraw => (
                &[Actor::Brand],
                &[S::Offered],
                S::Withdrawn,
                Effects::CLOSE_WITH_REFUND,
            ),
            Self::Expire => (
                &[Actor::System],
                &[S::Offered],
                S::Expired,
                Effects::CLOSE_WITH_REFUND,
            ),
            Self::Cancel => (
                &[Actor::Brand],
                &[S::Accepted],
                S::Cancelled,
                Effects::CLOSE,
            ),
            Self::Submit => (
                &[Actor::Creator],
                &[S::Accepted],
                S::Submitted,
                Effects {
                    clears_revision_note: true,
                    ..Effects::milestone(Milestone::Submitted)
                },
            ),
            Self::RequestRevision => (&[Actor::Brand], &[S::Submitted], S::Accepted, Effects::NONE),
            Self::Approve => (
                &[Actor::Brand],
                &[S::Submitted],
                S::Approved,
                Effects::milestone(Milestone::Approved),
            ),
            Self::MarkPaid => (
                &[Actor::Brand],
                &[S::Approved],
                S::Paid,
                Effects::milestone(Milestone::PaidMarked),
            ),
            Self::ConfirmPayment => (
                &[Actor::Creator],
                &[S::Paid],
                S::Completed,
                Effects {
                    closes: true,
                    ..Effects::milestone(Milestone::Completed)
                },
            ),
            Self::Dispute => (
                PARTIES,
                &[S::Accepted, S::Submitted, S::Approved, S::Paid],
                S::Disputed,
                Effects::milestone(Milestone::Disputed),
            ),
            Self::ResolveCompleted => (
                &[Actor::Admin],
                &[S::Disputed],
                S::Completed,
                Effects {
                    closes: true,
                    ..Effects::milestone(Milestone::Completed)
                },
            ),
            Self::ResolveCancelled => (
                &[Actor::Admin],
                &[S::Disputed],
                S::Cancelled,
                Effects::CLOSE,
            ),
        };
        Rule {
            action: self,
            actors,
            from,
            to,
            effects,
        }
    }
}

/// One row of the transition table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub action: DealAction,
    pub actors: &'static [Actor],
    pub from: &'static [DealStatus],
    pub to: DealStatus,
    pub effects: Effects,
}

/// The timestamp column a transition stamps with `now()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Milestone {
    Accepted,
    Submitted,
    Approved,
    PaidMarked,
    Completed,
    Disputed,
}

impl Milestone {
    /// The `deals` column it sets.
    pub const fn column(self) -> &'static str {
        match self {
            Self::Accepted => "accepted_at",
            Self::Submitted => "submitted_at",
            Self::Approved => "approved_at",
            Self::PaidMarked => "paid_marked_at",
            Self::Completed => "completed_at",
            Self::Disputed => "disputed_at",
        }
    }
}

/// What a transition does besides changing the status. Applied in the same database
/// transaction as the status change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effects {
    /// Give the brand its offer Spark back (`offer_refund`).
    pub refund_spark: bool,
    /// Stamp this timestamp column.
    pub milestone: Option<Milestone>,
    /// The deal is now closed: set `closed_at`.
    pub closes: bool,
    /// Clear `revision_note` (a new submission answers the revision request).
    pub clears_revision_note: bool,
}

impl Effects {
    pub const NONE: Self = Self {
        refund_spark: false,
        milestone: None,
        closes: false,
        clears_revision_note: false,
    };
    const CLOSE: Self = Self {
        closes: true,
        ..Self::NONE
    };
    const CLOSE_WITH_REFUND: Self = Self {
        refund_spark: true,
        closes: true,
        ..Self::NONE
    };

    const fn milestone(milestone: Milestone) -> Self {
        Self {
            milestone: Some(milestone),
            ..Self::NONE
        }
    }
}

/// An allowed transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transition {
    pub action: DealAction,
    pub from: DealStatus,
    pub to: DealStatus,
    pub effects: Effects,
}

/// Why a transition is not allowed. The API answers 409 `invalid_state` for all of
/// them (non-participants never get this far: they get 404).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TransitionError {
    /// This actor never performs this action (e.g. a brand accepting).
    #[error("{} is not allowed for this party", .action.as_str())]
    WrongActor { action: DealAction },
    /// The action is not possible from the current status.
    #[error("cannot {} a deal that is {}", .action.as_str(), .status.as_str())]
    InvalidState {
        action: DealAction,
        status: DealStatus,
    },
    /// The offer is past `expires_at`; only the expiry job may touch it now.
    #[error("the offer has expired")]
    OfferLapsed,
}

/// The transition table (pure): may `actor` perform `action` on a deal in `status`,
/// and where does it lead?
pub fn transition(
    status: DealStatus,
    action: DealAction,
    actor: Actor,
) -> Result<Transition, TransitionError> {
    let rule = action.rule();
    if !rule.actors.contains(&actor) {
        return Err(TransitionError::WrongActor { action });
    }
    if !rule.from.contains(&status) {
        return Err(TransitionError::InvalidState { action, status });
    }
    Ok(Transition {
        action,
        from: status,
        to: rule.to,
        effects: rule.effects,
    })
}

/// Whether an `offered` deal is past its expiry time but not yet expired by the job.
/// Such an offer can no longer be accepted, declined or withdrawn; the job expires it
/// (and refunds the Spark) within a minute.
pub fn offer_lapsed(status: DealStatus, expires_at: OffsetDateTime, now: OffsetDateTime) -> bool {
    status == DealStatus::Offered && expires_at <= now
}

/// [`transition`] for a deal as it is at `now`: a lapsed offer only accepts
/// [`DealAction::Expire`].
pub fn transition_at(
    status: DealStatus,
    lapsed: bool,
    action: DealAction,
    actor: Actor,
) -> Result<Transition, TransitionError> {
    let transition = transition(status, action, actor)?;
    if lapsed && action != DealAction::Expire {
        return Err(TransitionError::OfferLapsed);
    }
    Ok(transition)
}

/// Actions `actor` may perform now, in table order.
pub fn allowed_actions(status: DealStatus, lapsed: bool, actor: Actor) -> Vec<DealAction> {
    DealAction::ALL
        .into_iter()
        .filter(|action| transition_at(status, lapsed, *action, actor).is_ok())
        .collect()
}

// ---------------------------------------------------------------- action bodies

pub const DECLINE_REASON_MAX_LEN: usize = 500;
pub const CANCEL_REASON_MAX_LEN: usize = 500;
pub const REVISION_NOTE_MAX_LEN: usize = 1000;
pub const DISPUTE_REASON_MAX_LEN: usize = 1000;
pub const PAYMENT_REFERENCE_MAX_LEN: usize = 200;
pub const MESSAGE_MAX_LEN: usize = 2000;

/// A free-text field of an action body (multi-line, trimmed, control characters
/// rejected, at most `max` characters). Blank counts as missing: `Ok(None)` when not
/// `required`, else an error.
pub fn parse_note(raw: Option<&str>, max: usize, required: bool) -> Result<Option<String>, String> {
    let value = match raw {
        Some(raw) => normalize_multi_line(raw)?,
        None => None,
    };
    match value {
        None if required => Err("This field is required.".to_owned()),
        None => Ok(None),
        Some(value) if value.chars().count() > max => {
            Err(format!("Must be at most {max} characters."))
        }
        Some(value) => Ok(Some(value)),
    }
}

/// A chat message: multi-line, 1-2000 characters, no control characters.
pub fn parse_message_body(raw: &str) -> Result<String, String> {
    parse_note(Some(raw), MESSAGE_MAX_LEN, false)?.ok_or_else(|| "Write a message.".to_owned())
}

/// `mark-paid {reference?}`: a single-line payment reference (bank or wallet
/// transaction id), whitespace collapsed, at most 200 characters. Blank is `None`.
pub fn parse_payment_reference(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw else { return Ok(None) };
    if has_control_chars(raw) {
        return Err(CONTROL_CHARS_MESSAGE.to_owned());
    }
    match normalize_single_line(raw) {
        Some(value) if value.chars().count() > PAYMENT_REFERENCE_MAX_LEN => Err(format!(
            "Must be at most {PAYMENT_REFERENCE_MAX_LEN} characters."
        )),
        value => Ok(value),
    }
}

// ---------------------------------------------------------------- post links

/// Longest `post_url` accepted (the column's limit).
pub const POST_URL_MAX_LEN: usize = 500;

/// What an Instagram permalink points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostKind {
    /// `/p/{code}/`: a photo, carousel or (older) video post.
    Post,
    /// `/reel/{code}/` (also `/reels/`).
    Reel,
}

impl PostKind {
    /// The permalink path segment.
    pub const fn segment(self) -> &'static str {
        match self {
            Self::Post => "p",
            Self::Reel => "reel",
        }
    }
}

/// A submitted deliverable link, normalized to Instagram's canonical permalink form:
/// `https://www.instagram.com/p/{code}/` or `https://www.instagram.com/reel/{code}/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostLink {
    pub url: String,
    pub shortcode: String,
    pub kind: PostKind,
}

const POST_URL_MESSAGE: &str = "Paste the link to your Instagram post or reel, like https://www.instagram.com/p/… or https://www.instagram.com/reel/….";

/// `submit {post_url}`: an Instagram post or reel permalink. Accepts what people copy
/// from the app (`http`, no scheme, `m.` host, a username segment, `?igsh=` tracking,
/// a `#fragment`, no trailing slash) and returns the canonical https permalink.
pub fn parse_post_url(raw: Option<&str>) -> Result<PostLink, String> {
    let raw = raw.map(str::trim).unwrap_or_default();
    if raw.is_empty() {
        return Err("Paste the link to your Instagram post or reel.".to_owned());
    }
    if raw.chars().count() > POST_URL_MAX_LEN {
        return Err(format!("Must be at most {POST_URL_MAX_LEN} characters."));
    }
    if has_control_chars(raw) || raw.chars().any(char::is_whitespace) {
        return Err(POST_URL_MESSAGE.to_owned());
    }
    let with_scheme = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("https://{raw}")
    };
    let invalid = || POST_URL_MESSAGE.to_owned();
    let url = url::Url::parse(&with_scheme).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(invalid());
    }
    let host = url.host_str().unwrap_or_default();
    if !matches!(
        host,
        "instagram.com" | "www.instagram.com" | "m.instagram.com"
    ) {
        return Err(invalid());
    }
    let segments: Vec<&str> = url
        .path_segments()
        .map(|segments| segments.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    // `[username/]p|reel|reels/{code}`.
    let (kind_at, kind) = segments
        .iter()
        .enumerate()
        .take(2)
        .find_map(|(i, segment)| match *segment {
            "p" => Some((i, PostKind::Post)),
            "reel" | "reels" => Some((i, PostKind::Reel)),
            _ => None,
        })
        .ok_or_else(invalid)?;
    if segments.len() != kind_at + 2 {
        return Err(invalid());
    }
    if kind_at == 1 && !is_instagram_username(segments[0]) {
        return Err(invalid());
    }
    let code = segments[kind_at + 1];
    let valid_code = (5..=64).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !valid_code {
        return Err(invalid());
    }
    Ok(PostLink {
        url: format!("https://www.instagram.com/{}/{code}/", kind.segment()),
        shortcode: code.to_owned(),
        kind,
    })
}

fn is_instagram_username(segment: &str) -> bool {
    (1..=30).contains(&segment.len())
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

// ---------------------------------------------------------------- pays on time

/// Deals counted for the pays-on-time score: the brand's last 12 paid deals.
pub const PAYS_ON_TIME_WINDOW: u32 = 12;
/// Fewer paid deals than this shows "New" instead of a score.
pub const PAYS_ON_TIME_MIN_DEALS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum PaysOnTimeLabel {
    /// Fewer than 2 paid deals: show "New".
    New,
    /// Show `score`.
    Score,
}

/// SPEC §4: of the brand's last 12 paid deals, the share marked paid on or before
/// `payment_due` (Asia/Karachi dates).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PaysOnTime {
    /// Percentage 0-100; `null` while `label` is `new`.
    #[cfg_attr(feature = "openapi", schema(required = true, example = 92))]
    pub score: Option<u8>,
    /// Paid deals counted (the last 12 at most).
    pub paid_count: u32,
    pub label: PaysOnTimeLabel,
}

impl PaysOnTime {
    /// From the number of counted paid deals and how many of them were on time.
    pub fn from_counts(paid: u32, on_time: u32) -> Self {
        let paid_count = paid.min(PAYS_ON_TIME_WINDOW);
        let on_time = on_time.min(paid_count);
        if paid_count < PAYS_ON_TIME_MIN_DEALS {
            return Self {
                score: None,
                paid_count,
                label: PaysOnTimeLabel::New,
            };
        }
        let percent = (on_time * 100 + paid_count / 2) / paid_count;
        Self {
            score: u8::try_from(percent).ok(),
            paid_count,
            label: PaysOnTimeLabel::Score,
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const ACTORS: [Actor; 4] = [Actor::Brand, Actor::Creator, Actor::Admin, Actor::System];

    /// The SPEC §4 table, written out independently of [`DealAction::rule`]:
    /// `(action, actors, from, to)`.
    fn spec_table() -> Vec<(DealAction, Vec<Actor>, Vec<DealStatus>, DealStatus)> {
        use Actor::{Admin, Brand, Creator, System};
        use DealAction as A;
        use DealStatus as S;
        vec![
            (A::Accept, vec![Creator], vec![S::Offered], S::Accepted),
            (A::Decline, vec![Creator], vec![S::Offered], S::Declined),
            (A::Withdraw, vec![Brand], vec![S::Offered], S::Withdrawn),
            (A::Expire, vec![System], vec![S::Offered], S::Expired),
            (A::Cancel, vec![Brand], vec![S::Accepted], S::Cancelled),
            (A::Submit, vec![Creator], vec![S::Accepted], S::Submitted),
            (
                A::RequestRevision,
                vec![Brand],
                vec![S::Submitted],
                S::Accepted,
            ),
            (A::Approve, vec![Brand], vec![S::Submitted], S::Approved),
            (A::MarkPaid, vec![Brand], vec![S::Approved], S::Paid),
            (
                A::ConfirmPayment,
                vec![Creator],
                vec![S::Paid],
                S::Completed,
            ),
            (
                A::Dispute,
                vec![Brand, Creator],
                vec![S::Accepted, S::Submitted, S::Approved, S::Paid],
                S::Disputed,
            ),
            (
                A::ResolveCompleted,
                vec![Admin],
                vec![S::Disputed],
                S::Completed,
            ),
            (
                A::ResolveCancelled,
                vec![Admin],
                vec![S::Disputed],
                S::Cancelled,
            ),
        ]
    }

    #[test]
    fn every_action_status_actor_combination_matches_the_spec() {
        let table = spec_table();
        assert_eq!(table.len(), DealAction::ALL.len());
        let mut allowed = 0;
        for (action, actors, from, to) in &table {
            for status in DealStatus::ALL {
                for actor in ACTORS {
                    let result = transition(status, *action, actor);
                    if !actors.contains(&actor) {
                        assert_eq!(
                            result,
                            Err(TransitionError::WrongActor { action: *action }),
                            "{action:?} by {actor:?} from {status:?}"
                        );
                    } else if !from.contains(&status) {
                        assert_eq!(
                            result,
                            Err(TransitionError::InvalidState {
                                action: *action,
                                status
                            }),
                            "{action:?} by {actor:?} from {status:?}"
                        );
                    } else {
                        let transition = result.expect("allowed");
                        assert_eq!(transition.to, *to);
                        assert_eq!(transition.from, status);
                        assert_eq!(transition.action, *action);
                        allowed += 1;
                    }
                }
            }
        }
        // 12 single-actor/single-status rows + dispute (2 actors x 4 statuses).
        assert_eq!(allowed, 12 + 8);
    }

    #[test]
    fn terminal_statuses_allow_nothing() {
        for status in DealStatus::ALL.into_iter().filter(|s| s.is_terminal()) {
            for actor in ACTORS {
                assert!(
                    allowed_actions(status, false, actor).is_empty(),
                    "{status:?} {actor:?}"
                );
            }
        }
        assert!(!DealStatus::Disputed.is_terminal());
        assert!(!DealStatus::Offered.is_terminal());
    }

    #[test]
    fn refunds_only_for_offers_that_never_started() {
        for action in DealAction::ALL {
            let refund = action.rule().effects.refund_spark;
            let expected = matches!(
                action,
                DealAction::Decline | DealAction::Withdraw | DealAction::Expire
            );
            assert_eq!(refund, expected, "{action:?}");
        }
        // Accepting keeps the Spark; later cancellations don't refund.
        assert!(!DealAction::Accept.rule().effects.refund_spark);
        assert!(!DealAction::Cancel.rule().effects.refund_spark);
        assert!(!DealAction::ResolveCancelled.rule().effects.refund_spark);
    }

    #[test]
    fn closing_and_milestones() {
        for action in DealAction::ALL {
            let rule = action.rule();
            assert_eq!(
                rule.effects.closes,
                rule.to.is_terminal(),
                "{action:?} closes iff it ends in a terminal status"
            );
        }
        let milestone = |a: DealAction| a.rule().effects.milestone;
        assert_eq!(milestone(DealAction::Accept), Some(Milestone::Accepted));
        assert_eq!(milestone(DealAction::Submit), Some(Milestone::Submitted));
        assert_eq!(milestone(DealAction::Approve), Some(Milestone::Approved));
        assert_eq!(milestone(DealAction::MarkPaid), Some(Milestone::PaidMarked));
        assert_eq!(
            milestone(DealAction::ConfirmPayment),
            Some(Milestone::Completed)
        );
        assert_eq!(
            milestone(DealAction::ResolveCompleted),
            Some(Milestone::Completed)
        );
        assert_eq!(milestone(DealAction::Dispute), Some(Milestone::Disputed));
        assert_eq!(Milestone::Disputed.column(), "disputed_at");
        for action in [
            DealAction::Decline,
            DealAction::Withdraw,
            DealAction::Expire,
            DealAction::Cancel,
            DealAction::RequestRevision,
            DealAction::ResolveCancelled,
        ] {
            assert_eq!(milestone(action), None, "{action:?}");
        }
        assert_eq!(Milestone::PaidMarked.column(), "paid_marked_at");
        assert!(DealAction::Submit.rule().effects.clears_revision_note);
        assert_eq!(
            DealAction::ALL
                .iter()
                .filter(|a| a.rule().effects.clears_revision_note)
                .count(),
            1
        );
    }

    #[test]
    fn allowed_actions_per_party() {
        use DealAction as A;
        use DealStatus as S;
        assert_eq!(
            allowed_actions(S::Offered, false, Actor::Creator),
            [A::Accept, A::Decline]
        );
        assert_eq!(
            allowed_actions(S::Offered, false, Actor::Brand),
            [A::Withdraw]
        );
        assert_eq!(
            allowed_actions(S::Offered, false, Actor::System),
            [A::Expire]
        );
        assert_eq!(
            allowed_actions(S::Accepted, false, Actor::Brand),
            [A::Cancel, A::Dispute]
        );
        assert_eq!(
            allowed_actions(S::Accepted, false, Actor::Creator),
            [A::Submit, A::Dispute]
        );
        assert_eq!(
            allowed_actions(S::Submitted, false, Actor::Brand),
            [A::RequestRevision, A::Approve, A::Dispute]
        );
        assert_eq!(
            allowed_actions(S::Paid, false, Actor::Creator),
            [A::ConfirmPayment, A::Dispute]
        );
        assert_eq!(
            allowed_actions(S::Disputed, false, Actor::Admin),
            [A::ResolveCompleted, A::ResolveCancelled]
        );
        assert!(allowed_actions(S::Disputed, false, Actor::Brand).is_empty());
    }

    #[test]
    fn lapsed_offers_only_expire() {
        let now = datetime!(2026-12-02 10:00 UTC);
        assert!(offer_lapsed(DealStatus::Offered, now, now));
        assert!(offer_lapsed(
            DealStatus::Offered,
            now - time::Duration::seconds(1),
            now
        ));
        assert!(!offer_lapsed(
            DealStatus::Offered,
            now + time::Duration::seconds(1),
            now
        ));
        assert!(!offer_lapsed(DealStatus::Accepted, now, now));

        assert_eq!(
            transition_at(
                DealStatus::Offered,
                true,
                DealAction::Accept,
                Actor::Creator
            ),
            Err(TransitionError::OfferLapsed)
        );
        assert_eq!(
            transition_at(
                DealStatus::Offered,
                true,
                DealAction::Withdraw,
                Actor::Brand
            ),
            Err(TransitionError::OfferLapsed)
        );
        assert!(
            transition_at(DealStatus::Offered, true, DealAction::Expire, Actor::System).is_ok()
        );
        // A wrong actor is still reported as such.
        assert_eq!(
            transition_at(DealStatus::Offered, true, DealAction::Accept, Actor::Brand),
            Err(TransitionError::WrongActor {
                action: DealAction::Accept
            })
        );
        assert!(allowed_actions(DealStatus::Offered, true, Actor::Creator).is_empty());
        assert!(allowed_actions(DealStatus::Offered, true, Actor::Brand).is_empty());
    }

    #[test]
    fn chat_follows_the_status() {
        use DealStatus as S;
        for status in [S::Offered, S::Declined, S::Withdrawn, S::Expired] {
            assert_eq!(
                status.chat(),
                ChatState {
                    open: false,
                    read_only: false
                }
            );
            assert!(!status.chat().can_post());
        }
        for status in [S::Accepted, S::Submitted, S::Approved, S::Paid] {
            assert!(status.chat().open && !status.chat().read_only);
            assert!(status.chat().can_post());
        }
        for status in [S::Completed, S::Cancelled, S::Disputed] {
            assert!(status.chat().open && status.chat().read_only);
            assert!(!status.chat().can_post());
        }
    }

    #[test]
    fn every_status_is_in_one_tab() {
        let mut all: Vec<&str> = DealTab::ALL
            .into_iter()
            .flat_map(DealTab::statuses)
            .collect();
        all.sort_unstable();
        let mut expected: Vec<&str> = DealStatus::ALL.map(DealStatus::as_str).to_vec();
        expected.sort_unstable();
        assert_eq!(all, expected);
        assert_eq!(DealTab::Offers.statuses(), ["offered"]);
        assert_eq!(
            DealTab::Active.statuses(),
            ["accepted", "submitted", "approved", "paid", "disputed"]
        );
        assert_eq!(
            DealTab::Closed.statuses(),
            ["completed", "declined", "withdrawn", "cancelled", "expired"]
        );
    }

    #[test]
    fn names_round_trip() {
        for status in DealStatus::ALL {
            assert_eq!(DealStatus::parse(status.as_str()), Some(status));
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                serde_json::json!(status.as_str())
            );
        }
        for action in DealAction::ALL {
            assert_eq!(DealAction::parse(action.as_str()), Some(action));
            assert_eq!(
                serde_json::to_value(action).unwrap(),
                serde_json::json!(action.as_str())
            );
        }
        assert_eq!(DealStatus::parse("nope"), None);
        assert_eq!(DealAction::parse("request_revision"), None);
    }

    #[test]
    fn notes_and_messages() {
        assert_eq!(parse_note(None, 500, false), Ok(None));
        assert_eq!(parse_note(Some("  \n "), 500, false), Ok(None));
        assert!(parse_note(Some(" "), 500, true).is_err());
        assert!(parse_note(None, 500, true).is_err());
        assert_eq!(
            parse_note(Some("  Budget   changed\r\n\r\n\r\nsorry "), 500, true),
            Ok(Some("Budget changed\n\nsorry".to_owned()))
        );
        assert!(parse_note(Some(&"a".repeat(501)), 500, false).is_err());
        assert!(parse_note(Some(&"a".repeat(500)), 500, false).is_ok());
        assert!(parse_note(Some("a\u{7}b"), 500, false).is_err());

        assert_eq!(
            parse_message_body(" Salam!\nKab tak?  "),
            Ok("Salam!\nKab tak?".to_owned())
        );
        assert_eq!(
            parse_message_body("   "),
            Err("Write a message.".to_owned())
        );
        assert_eq!(parse_message_body(""), Err("Write a message.".to_owned()));
        assert!(parse_message_body(&"x".repeat(2001)).is_err());
        assert!(parse_message_body(&"x".repeat(2000)).is_ok());
        assert!(parse_message_body("bad\u{0}char").is_err());
        assert!(parse_message_body("tab\tok").is_ok());
    }

    #[test]
    fn pays_on_time_score() {
        let new = PaysOnTime::from_counts(0, 0);
        assert_eq!(new.label, PaysOnTimeLabel::New);
        assert_eq!(new.score, None);
        assert_eq!(PaysOnTime::from_counts(1, 1).label, PaysOnTimeLabel::New);
        let two = PaysOnTime::from_counts(2, 1);
        assert_eq!(two.label, PaysOnTimeLabel::Score);
        assert_eq!(two.score, Some(50));
        assert_eq!(PaysOnTime::from_counts(3, 2).score, Some(67));
        assert_eq!(PaysOnTime::from_counts(12, 12).score, Some(100));
        assert_eq!(PaysOnTime::from_counts(12, 0).score, Some(0));
        // Never more than the window, never more on time than paid.
        let capped = PaysOnTime::from_counts(30, 40);
        assert_eq!(capped.paid_count, 12);
        assert_eq!(capped.score, Some(100));
        assert_eq!(
            serde_json::to_value(new).unwrap(),
            serde_json::json!({"score": null, "paid_count": 0, "label": "new"})
        );
    }

    #[test]
    fn post_links_are_normalized() {
        for (raw, url, kind) in [
            (
                "https://www.instagram.com/p/C0deAbc123x/",
                "https://www.instagram.com/p/C0deAbc123x/",
                PostKind::Post,
            ),
            (
                "  http://instagram.com/reel/C0de-bc_23x?igsh=MWQ1ZGUxMzBkMA==  ",
                "https://www.instagram.com/reel/C0de-bc_23x/",
                PostKind::Reel,
            ),
            (
                "www.instagram.com/reels/C0deAbc123x/#comments",
                "https://www.instagram.com/reel/C0deAbc123x/",
                PostKind::Reel,
            ),
            (
                "HTTPS://M.Instagram.com/sana.styles/p/C0deAbc123x",
                "https://www.instagram.com/p/C0deAbc123x/",
                PostKind::Post,
            ),
        ] {
            let link = parse_post_url(Some(raw)).unwrap_or_else(|e| panic!("{raw}: {e}"));
            assert_eq!(link.url, url, "{raw}");
            assert_eq!(link.kind, kind, "{raw}");
        }
        assert_eq!(
            parse_post_url(Some("https://www.instagram.com/p/C0deAbc123x/"))
                .unwrap()
                .shortcode,
            "C0deAbc123x"
        );
        for bad in [
            "",
            "   ",
            "not a link",
            "ftp://www.instagram.com/p/C0deAbc123x/",
            "https://evil.example/p/C0deAbc123x/",
            "https://www.instagram.com.evil.example/p/C0deAbc123x/",
            "https://user:pw@www.instagram.com/p/C0deAbc123x/",
            "https://www.instagram.com:8443/p/C0deAbc123x/",
            "https://www.instagram.com/sana.styles/",
            "https://www.instagram.com/stories/sana.styles/123/",
            "https://www.instagram.com/tv/C0deAbc123x/",
            "https://www.instagram.com/p/",
            "https://www.instagram.com/p/abc/",
            "https://www.instagram.com/p/C0deAbc123x/extra/",
            "https://www.instagram.com/a/b/p/C0deAbc123x/",
            "https://www.instagram.com/p/C0de%20bc123x/",
            "https://www.instagram.com/p/C0de\u{7}bc123x/",
        ] {
            assert!(parse_post_url(Some(bad)).is_err(), "{bad:?}");
        }
        assert!(parse_post_url(None).is_err());
        let long = format!("https://www.instagram.com/p/{}/", "a".repeat(500));
        assert_eq!(
            parse_post_url(Some(&long)),
            Err("Must be at most 500 characters.".to_owned())
        );
    }

    #[test]
    fn payment_references() {
        assert_eq!(parse_payment_reference(None), Ok(None));
        assert_eq!(parse_payment_reference(Some("   ")), Ok(None));
        assert_eq!(
            parse_payment_reference(Some("  JazzCash   TXN 123 ")),
            Ok(Some("JazzCash TXN 123".to_owned()))
        );
        assert!(parse_payment_reference(Some(&"r".repeat(201))).is_err());
        assert!(parse_payment_reference(Some(&"r".repeat(200))).is_ok());
        assert!(parse_payment_reference(Some("line\nbreak")).is_err());
    }
}
