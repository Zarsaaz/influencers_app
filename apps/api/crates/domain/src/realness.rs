//! Real-ness score (SPEC §5): an *estimate* of how genuine a creator's audience looks,
//! computed from public Instagram numbers only.
//!
//! [`compute`] is a pure function: the same input always gives the same score, factor
//! breakdown and reasons. Every reason has a stable [`ReasonKey`] so the web app can
//! translate it, plus an English `text` and an optional numeric `value`.

use serde::{Deserialize, Serialize};
use time::{Date, Duration, OffsetDateTime};

/// At most this many recent posts are used.
pub const MAX_POSTS: usize = 25;
/// Fewer usable posts than this gives the neutral score.
pub const MIN_POSTS: usize = 3;
/// Score when there is not enough data to judge.
pub const NEUTRAL_SCORE: u8 = 50;
/// Posts younger than this are still collecting likes, so they are ignored.
pub const MIN_POST_AGE: Duration = Duration::hours(24);

const ENGAGEMENT_MAX: i32 = 40;
const ENGAGEMENT_SUSPICIOUS_POINTS: i32 = 15;
const LIKES_MAX: i32 = 20;
const LIKES_UNIFORM_POINTS: i32 = 5;
const LIKES_ERRATIC_POINTS: i32 = 10;
const COMMENTS_MAX: i32 = 20;
const COMMENTS_HIGH_POINTS: i32 = 15;
const GROWTH_MAX: i32 = 20;
const GROWTH_NEUTRAL_POINTS: i32 = 15;

/// One recent post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Post {
    pub likes: u64,
    pub comments: u64,
    pub posted_at: OffsetDateTime,
}

/// A daily follower count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub taken_on: Date,
    pub followers: u64,
}

/// Everything the score looks at.
#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    pub followers: u64,
    pub follows: u64,
    /// Recent media in any order; only the newest [`MAX_POSTS`] older than 24h are used.
    pub posts: &'a [Post],
    /// Daily snapshots in any order (the caller passes the last ~90 days).
    pub snapshots: &'a [Snapshot],
    pub now: OffsetDateTime,
}

/// Which part of the score a [`Factor`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum FactorKey {
    /// Engagement rate compared with the follower tier's normal band (max 40).
    Engagement,
    /// How natural the spread of likes is (max 20).
    LikeConsistency,
    /// Comments per like (max 20).
    CommentQuality,
    /// Largest single-day follower jump (max 20).
    GrowthSanity,
    /// Following far more accounts than follow back (penalty, up to -10).
    FollowRatio,
}

/// Stable identifier of a [`Reason`], for translations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReasonKey {
    NotEnoughPosts,
    NoFollowers,
    EngagementInBand,
    EngagementAboveBand,
    EngagementLow,
    EngagementSuspicious,
    LikesNatural,
    LikesTooUniform,
    LikesErratic,
    LikesNone,
    CommentsHealthy,
    CommentsLow,
    CommentsVeryLow,
    CommentsHigh,
    GrowthSteady,
    GrowthSpike,
    GrowthUnknown,
    FollowRatioOk,
    FollowRatioHigh,
    FollowRatioVeryHigh,
}

impl ReasonKey {
    pub const ALL: [Self; 20] = [
        Self::NotEnoughPosts,
        Self::NoFollowers,
        Self::EngagementInBand,
        Self::EngagementAboveBand,
        Self::EngagementLow,
        Self::EngagementSuspicious,
        Self::LikesNatural,
        Self::LikesTooUniform,
        Self::LikesErratic,
        Self::LikesNone,
        Self::CommentsHealthy,
        Self::CommentsLow,
        Self::CommentsVeryLow,
        Self::CommentsHigh,
        Self::GrowthSteady,
        Self::GrowthSpike,
        Self::GrowthUnknown,
        Self::FollowRatioOk,
        Self::FollowRatioHigh,
        Self::FollowRatioVeryHigh,
    ];
}

/// Whether a reason helps or hurts the score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Positive,
    Neutral,
    Negative,
}

/// Coarse label for the score: `high` ≥ 75, `medium` 50-74, `low` < 50.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum Band {
    High,
    Medium,
    Low,
}

impl Band {
    pub const fn for_score(score: u8) -> Self {
        match score {
            75.. => Self::High,
            50..=74 => Self::Medium,
            _ => Self::Low,
        }
    }
}

/// A short human explanation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Reason {
    pub key: ReasonKey,
    /// English sentence, e.g. "Engagement of 4.2% is healthy for an account this size".
    pub text: String,
    pub tone: Tone,
    /// The number the reason is about (engagement %, comments per 100 likes, jump %,
    /// follow ratio…), rounded to 2 decimals; `null` when there is none.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub value: Option<f64>,
}

/// One scored part of the total.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Factor {
    pub key: FactorKey,
    /// Points earned (negative for the follow-ratio penalty).
    pub points: i32,
    /// Most points this factor can give (0 for the penalty).
    pub max: i32,
    pub reason: Reason,
}

/// The score with its breakdown. Always an estimate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Realness {
    /// 0-100.
    #[cfg_attr(feature = "openapi", schema(minimum = 0, maximum = 100, example = 82))]
    pub score: u8,
    pub band: Band,
    /// `true` when there was too little data and `score` is the neutral 50.
    pub insufficient_data: bool,
    /// Mean of (likes + comments) / followers over the used posts, in percent.
    #[cfg_attr(feature = "openapi", schema(example = 4.25))]
    pub engagement_rate: f64,
    /// Posts that went into the score.
    pub posts_used: u32,
    /// Empty when `insufficient_data`.
    pub factors: Vec<Factor>,
    /// Every reason, most serious first (negative, then neutral, then positive).
    pub reasons: Vec<Reason>,
}

/// Computes the Real-ness estimate (SPEC §5).
pub fn compute(input: &Input<'_>) -> Realness {
    let posts = usable_posts(input.posts, input.now);
    let engagement_rate = engagement_rate(&posts, input.followers);
    let posts_used = u32::try_from(posts.len()).unwrap_or(u32::MAX);

    if input.followers == 0 || posts.len() < MIN_POSTS {
        let reason = if input.followers == 0 {
            reason(
                ReasonKey::NoFollowers,
                "No followers yet to judge".to_owned(),
                Tone::Neutral,
                None,
            )
        } else {
            reason(
                ReasonKey::NotEnoughPosts,
                "Not enough recent posts to judge".to_owned(),
                Tone::Neutral,
                None,
            )
        };
        return Realness {
            score: NEUTRAL_SCORE,
            band: Band::for_score(NEUTRAL_SCORE),
            insufficient_data: true,
            engagement_rate: round2(engagement_rate),
            posts_used,
            factors: Vec::new(),
            reasons: vec![reason],
        };
    }

    let factors = vec![
        engagement_factor(input.followers, engagement_rate),
        like_consistency_factor(&posts),
        comment_quality_factor(&posts),
        growth_factor(input.snapshots),
        follow_ratio_factor(input.followers, input.follows),
    ];
    let total: i32 = factors.iter().map(|f| f.points).sum();
    let score = u8::try_from(total.clamp(0, 100)).unwrap_or(0);

    let mut reasons: Vec<Reason> = factors.iter().map(|f| f.reason.clone()).collect();
    reasons.sort_by_key(|r| match r.tone {
        Tone::Negative => 0,
        Tone::Neutral => 1,
        Tone::Positive => 2,
    });

    Realness {
        score,
        band: Band::for_score(score),
        insufficient_data: false,
        engagement_rate: round2(engagement_rate),
        posts_used,
        factors,
        reasons,
    }
}

/// The newest [`MAX_POSTS`] posts that are at least 24h old.
pub fn usable_posts(posts: &[Post], now: OffsetDateTime) -> Vec<Post> {
    let cutoff = now - MIN_POST_AGE;
    let mut usable: Vec<Post> = posts
        .iter()
        .copied()
        .filter(|p| p.posted_at <= cutoff)
        .collect();
    usable.sort_by_key(|p| std::cmp::Reverse(p.posted_at));
    usable.truncate(MAX_POSTS);
    usable
}

/// Mean of (likes + comments) / followers, in percent (0 without posts or followers).
pub fn engagement_rate(posts: &[Post], followers: u64) -> f64 {
    if posts.is_empty() || followers == 0 {
        return 0.0;
    }
    let followers = to_f64(followers);
    let sum: f64 = posts
        .iter()
        .map(|p| to_f64(p.likes.saturating_add(p.comments)) * 100.0 / followers)
        .sum();
    sum / to_f64(posts.len() as u64)
}

/// Normal engagement band `(low, high)` in percent for an account with `followers`.
pub const fn tier_band(followers: u64) -> (f64, f64) {
    match followers {
        2_000..5_000 => (4.0, 8.0),
        5_000..20_000 => (3.0, 6.0),
        20_000..=50_000 => (2.0, 4.0),
        _ => (1.5, 3.5),
    }
}

fn engagement_factor(followers: u64, er: f64) -> Factor {
    let (low, high) = tier_band(followers);
    let value = Some(round2(er));
    let (points, reason) = if er < low {
        (
            round_points(f64::from(ENGAGEMENT_MAX) * er / low),
            self::reason(
                ReasonKey::EngagementLow,
                format!("Engagement of {er:.1}% is low for an account this size"),
                Tone::Negative,
                value,
            ),
        )
    } else if er <= high {
        (
            ENGAGEMENT_MAX,
            self::reason(
                ReasonKey::EngagementInBand,
                format!("Engagement of {er:.1}% is healthy for an account this size"),
                Tone::Positive,
                value,
            ),
        )
    } else if er <= 3.0 * high {
        (
            ENGAGEMENT_MAX,
            self::reason(
                ReasonKey::EngagementAboveBand,
                format!("Engagement of {er:.1}% is above average for an account this size"),
                Tone::Positive,
                value,
            ),
        )
    } else {
        (
            ENGAGEMENT_SUSPICIOUS_POINTS,
            self::reason(
                ReasonKey::EngagementSuspicious,
                format!("Engagement of {er:.1}% is unusually high, which can mean bought likes"),
                Tone::Negative,
                value,
            ),
        )
    };
    Factor {
        key: FactorKey::Engagement,
        points,
        max: ENGAGEMENT_MAX,
        reason,
    }
}

/// Coefficient of variation (population standard deviation / mean); `None` when the mean is 0.
pub fn coefficient_of_variation(values: &[u64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let n = to_f64(values.len() as u64);
    let mean = values.iter().map(|&v| to_f64(v)).sum::<f64>() / n;
    if mean <= 0.0 {
        return None;
    }
    let variance = values
        .iter()
        .map(|&v| (to_f64(v) - mean).powi(2))
        .sum::<f64>()
        / n;
    Some(variance.sqrt() / mean)
}

fn like_consistency_factor(posts: &[Post]) -> Factor {
    let likes: Vec<u64> = posts.iter().map(|p| p.likes).collect();
    let (points, reason) = match coefficient_of_variation(&likes) {
        None => (
            LIKES_UNIFORM_POINTS,
            reason(
                ReasonKey::LikesNone,
                "Recent posts have no likes".to_owned(),
                Tone::Negative,
                None,
            ),
        ),
        Some(cv) if cv < 0.15 => (
            LIKES_UNIFORM_POINTS,
            reason(
                ReasonKey::LikesTooUniform,
                "Likes are almost identical on every post, which can mean automated likes"
                    .to_owned(),
                Tone::Negative,
                Some(round2(cv)),
            ),
        ),
        Some(cv) if cv > 1.5 => (
            LIKES_ERRATIC_POINTS,
            reason(
                ReasonKey::LikesErratic,
                "Likes swing wildly from post to post".to_owned(),
                Tone::Neutral,
                Some(round2(cv)),
            ),
        ),
        Some(cv) => (
            LIKES_MAX,
            reason(
                ReasonKey::LikesNatural,
                "Likes vary naturally from post to post".to_owned(),
                Tone::Positive,
                Some(round2(cv)),
            ),
        ),
    };
    Factor {
        key: FactorKey::LikeConsistency,
        points,
        max: LIKES_MAX,
        reason,
    }
}

fn comment_quality_factor(posts: &[Post]) -> Factor {
    let likes: u64 = posts.iter().map(|p| p.likes).sum();
    let comments: u64 = posts.iter().map(|p| p.comments).sum();
    // Multiply first so whole-number percentages stay exact at the band edges.
    let ratio = (likes > 0).then(|| to_f64(comments) * 100.0 / to_f64(likes));
    let very_low = || {
        reason(
            ReasonKey::CommentsVeryLow,
            "Almost no comments for the likes, which can mean bought likes".to_owned(),
            Tone::Negative,
            ratio.map(round2),
        )
    };
    let high = || {
        reason(
            ReasonKey::CommentsHigh,
            "Unusually many comments for the likes".to_owned(),
            Tone::Neutral,
            ratio.map(round2),
        )
    };
    let (points, reason) = match ratio {
        None if comments == 0 => (0, very_low()),
        Some(r) if r < 0.3 => (0, very_low()),
        Some(r) if r < 1.0 => (
            round_points(8.0 + (r - 0.3) / 0.7 * 12.0),
            reason(
                ReasonKey::CommentsLow,
                "Fewer comments than usual for the likes".to_owned(),
                Tone::Neutral,
                Some(round2(r)),
            ),
        ),
        Some(r) if r <= 5.0 => (
            COMMENTS_MAX,
            reason(
                ReasonKey::CommentsHealthy,
                "A healthy number of comments for the likes".to_owned(),
                Tone::Positive,
                Some(round2(r)),
            ),
        ),
        // Above 5%, or comments without any likes.
        None | Some(_) => (COMMENTS_HIGH_POINTS, high()),
    };
    Factor {
        key: FactorKey::CommentQuality,
        points,
        max: COMMENTS_MAX,
        reason,
    }
}

/// Largest single-day follower increase in percent between consecutive snapshots (a
/// jump across a gap of several days is spread over those days). `None` with fewer
/// than two snapshots.
pub fn largest_daily_jump(snapshots: &[Snapshot]) -> Option<f64> {
    let mut sorted = snapshots.to_vec();
    sorted.sort_by_key(|s| s.taken_on);
    sorted.dedup_by_key(|s| s.taken_on);
    if sorted.len() < 2 {
        return None;
    }
    let jump = sorted
        .windows(2)
        .filter_map(|pair| {
            let (prev, cur) = (pair[0], pair[1]);
            if prev.followers == 0 || cur.followers <= prev.followers {
                return None;
            }
            let days = (cur.taken_on - prev.taken_on).whole_days().max(1);
            let pct = to_f64(cur.followers - prev.followers) * 100.0 / to_f64(prev.followers);
            Some(pct / to_f64(days.unsigned_abs()))
        })
        .fold(0.0_f64, f64::max);
    Some(jump)
}

fn growth_factor(snapshots: &[Snapshot]) -> Factor {
    let (points, reason) = match largest_daily_jump(snapshots) {
        None => (
            GROWTH_NEUTRAL_POINTS,
            reason(
                ReasonKey::GrowthUnknown,
                "Not enough history yet to judge follower growth".to_owned(),
                Tone::Neutral,
                None,
            ),
        ),
        Some(jump) if jump <= 10.0 => (
            GROWTH_MAX,
            reason(
                ReasonKey::GrowthSteady,
                "Follower growth looks steady".to_owned(),
                Tone::Positive,
                Some(round2(jump)),
            ),
        ),
        Some(jump) => (
            round_points(f64::from(GROWTH_MAX) * (50.0 - jump) / 40.0).max(0),
            reason(
                ReasonKey::GrowthSpike,
                format!("Followers jumped {jump:.0}% in a single day"),
                Tone::Negative,
                Some(round2(jump)),
            ),
        ),
    };
    Factor {
        key: FactorKey::GrowthSanity,
        points,
        max: GROWTH_MAX,
        reason,
    }
}

fn follow_ratio_factor(followers: u64, follows: u64) -> Factor {
    let ratio = to_f64(follows) / to_f64(followers.max(1));
    let value = Some(round2(ratio));
    let (points, reason) = if ratio > 3.0 {
        (
            -10,
            reason(
                ReasonKey::FollowRatioVeryHigh,
                "Follows more than 3 times as many accounts as follow back".to_owned(),
                Tone::Negative,
                value,
            ),
        )
    } else if ratio > 1.5 {
        (
            -5,
            reason(
                ReasonKey::FollowRatioHigh,
                "Follows many more accounts than follow back".to_owned(),
                Tone::Negative,
                value,
            ),
        )
    } else {
        (
            0,
            reason(
                ReasonKey::FollowRatioOk,
                "Follows a normal number of accounts".to_owned(),
                Tone::Positive,
                value,
            ),
        )
    };
    Factor {
        key: FactorKey::FollowRatio,
        points,
        max: 0,
        reason,
    }
}

fn reason(key: ReasonKey, text: String, tone: Tone, value: Option<f64>) -> Reason {
    Reason {
        key,
        text,
        tone,
        value,
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "follower, like and post counts are far below 2^52"
)]
fn to_f64(n: u64) -> f64 {
    n as f64
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is rounded and clamped to a small range first"
)]
fn round_points(x: f64) -> i32 {
    x.round().clamp(-1000.0, 1000.0) as i32
}

/// Rounds to 2 decimals (for display values).
pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-02 12:00 UTC);

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// `n` posts, one per day starting two days ago, with the given likes/comments.
    fn posts(likes: &[u64], comments: &[u64]) -> Vec<Post> {
        likes
            .iter()
            .zip(comments)
            .enumerate()
            .map(|(i, (&likes, &comments))| Post {
                likes,
                comments,
                posted_at: NOW - Duration::days(2 + i64::try_from(i).unwrap()),
            })
            .collect()
    }

    fn uniform_posts(n: usize, likes: u64, comments: u64) -> Vec<Post> {
        posts(&vec![likes; n], &vec![comments; n])
    }

    /// Ten posts with natural variation (CV ≈ 0.25) averaging `mean` likes and ~2% comments.
    fn natural_posts(mean: u64) -> Vec<Post> {
        let percents = [60, 80, 100, 120, 140, 70, 90, 110, 130, 100];
        let likes: Vec<u64> = percents.iter().map(|p| mean * p / 100).collect();
        let comments: Vec<u64> = likes.iter().map(|l| l / 50).collect();
        posts(&likes, &comments)
    }

    fn input<'a>(
        followers: u64,
        follows: u64,
        posts: &'a [Post],
        snapshots: &'a [Snapshot],
    ) -> Input<'a> {
        Input {
            followers,
            follows,
            posts,
            snapshots,
            now: NOW,
        }
    }

    fn factor(r: &Realness, key: FactorKey) -> &Factor {
        r.factors.iter().find(|f| f.key == key).expect("factor")
    }

    fn snaps(counts: &[(Date, u64)]) -> Vec<Snapshot> {
        counts
            .iter()
            .map(|&(taken_on, followers)| Snapshot {
                taken_on,
                followers,
            })
            .collect()
    }

    // ------------------------------------------------------------ data selection

    #[test]
    fn ignores_posts_younger_than_a_day_and_keeps_the_newest_25() {
        let mut all = uniform_posts(30, 100, 2);
        all.push(Post {
            likes: 1,
            comments: 0,
            posted_at: NOW - Duration::hours(23),
        });
        let usable = usable_posts(&all, NOW);
        assert_eq!(usable.len(), MAX_POSTS);
        assert!(usable.iter().all(|p| p.likes == 100));
        assert_eq!(usable[0].posted_at, NOW - Duration::days(2));
        // Exactly 24h old counts.
        let edge = [Post {
            likes: 5,
            comments: 0,
            posted_at: NOW - Duration::hours(24),
        }];
        assert_eq!(usable_posts(&edge, NOW).len(), 1);
    }

    #[test]
    fn engagement_rate_is_mean_of_per_post_rates_in_percent() {
        let p = posts(&[300, 500], &[0, 0]);
        // (3% + 5%) / 2
        assert!(approx(engagement_rate(&p, 10_000), 4.0));
        assert!(approx(engagement_rate(&p, 0), 0.0));
        assert!(approx(engagement_rate(&[], 10_000), 0.0));
    }

    // ------------------------------------------------------------ insufficient data

    #[test]
    fn fewer_than_three_posts_is_a_neutral_50() {
        let p = uniform_posts(2, 400, 10);
        let r = compute(&input(10_000, 300, &p, &[]));
        assert_eq!(r.score, 50);
        assert!(r.insufficient_data);
        assert_eq!(r.factors, Vec::<Factor>::new());
        assert_eq!(r.reasons.len(), 1);
        assert_eq!(r.reasons[0].key, ReasonKey::NotEnoughPosts);
        assert_eq!(r.reasons[0].text, "Not enough recent posts to judge");
        assert_eq!(r.posts_used, 2);
        assert!(approx(r.engagement_rate, 4.1));
        assert_eq!(r.band, Band::Medium);
    }

    #[test]
    fn fresh_posts_do_not_count_towards_the_minimum() {
        let p: Vec<Post> = (0..5)
            .map(|h| Post {
                likes: 100,
                comments: 3,
                posted_at: NOW - Duration::hours(h),
            })
            .collect();
        let r = compute(&input(5_000, 100, &p, &[]));
        assert!(r.insufficient_data);
        assert_eq!(r.posts_used, 0);
    }

    #[test]
    fn zero_followers_is_neutral() {
        let p = uniform_posts(5, 10, 1);
        let r = compute(&input(0, 10, &p, &[]));
        assert_eq!(r.score, 50);
        assert!(r.insufficient_data);
        assert_eq!(r.reasons[0].key, ReasonKey::NoFollowers);
    }

    // ------------------------------------------------------------ engagement

    #[test]
    fn tier_bands_follow_the_spec() {
        assert_eq!(tier_band(1_999), (1.5, 3.5));
        assert_eq!(tier_band(2_000), (4.0, 8.0));
        assert_eq!(tier_band(4_999), (4.0, 8.0));
        assert_eq!(tier_band(5_000), (3.0, 6.0));
        assert_eq!(tier_band(19_999), (3.0, 6.0));
        assert_eq!(tier_band(20_000), (2.0, 4.0));
        assert_eq!(tier_band(50_000), (2.0, 4.0));
        assert_eq!(tier_band(50_001), (1.5, 3.5));
        assert_eq!(tier_band(1_000_000), (1.5, 3.5));
    }

    #[test]
    fn engagement_within_and_above_the_band_gets_full_points() {
        for (er, key) in [
            (3.0, ReasonKey::EngagementInBand),
            (6.0, ReasonKey::EngagementInBand),
            (6.01, ReasonKey::EngagementAboveBand),
            (18.0, ReasonKey::EngagementAboveBand),
        ] {
            let f = engagement_factor(10_000, er);
            assert_eq!(f.points, 40, "{er}");
            assert_eq!(f.max, 40);
            assert_eq!(f.reason.key, key, "{er}");
            assert_eq!(f.reason.tone, Tone::Positive);
        }
    }

    #[test]
    fn engagement_below_the_band_scales_linearly_to_zero() {
        // 10k followers: band 3-6%.
        assert_eq!(engagement_factor(10_000, 1.5).points, 20);
        assert_eq!(engagement_factor(10_000, 0.75).points, 10);
        assert_eq!(engagement_factor(10_000, 0.0).points, 0);
        assert_eq!(engagement_factor(10_000, 2.99).points, 40);
        let low = engagement_factor(10_000, 1.5);
        assert_eq!(low.reason.key, ReasonKey::EngagementLow);
        assert_eq!(low.reason.tone, Tone::Negative);
        assert_eq!(low.reason.value, Some(1.5));
        assert_eq!(
            low.reason.text,
            "Engagement of 1.5% is low for an account this size"
        );
    }

    #[test]
    fn engagement_above_three_times_the_band_is_suspicious() {
        let f = engagement_factor(10_000, 18.01);
        assert_eq!(f.points, 15);
        assert_eq!(f.reason.key, ReasonKey::EngagementSuspicious);
        assert_eq!(f.reason.tone, Tone::Negative);
        // Other tiers: 30k followers → band 2-4%, so above 12% is suspicious.
        assert_eq!(engagement_factor(30_000, 12.0).points, 40);
        assert_eq!(engagement_factor(30_000, 12.5).points, 15);
    }

    // ------------------------------------------------------------ likes

    #[test]
    fn coefficient_of_variation_basics() {
        assert_eq!(coefficient_of_variation(&[]), None);
        assert_eq!(coefficient_of_variation(&[0, 0, 0]), None);
        assert!(approx(coefficient_of_variation(&[5, 5, 5]).unwrap(), 0.0));
        // mean 2, population sd 1
        assert!(approx(coefficient_of_variation(&[1, 3]).unwrap(), 0.5));
    }

    #[test]
    fn like_consistency_bands() {
        let natural = like_consistency_factor(&posts(&[70, 100, 130], &[0, 0, 0]));
        assert_eq!(natural.points, 20);
        assert_eq!(natural.reason.key, ReasonKey::LikesNatural);

        let uniform = like_consistency_factor(&uniform_posts(5, 100, 0));
        assert_eq!(uniform.points, 5);
        assert_eq!(uniform.reason.key, ReasonKey::LikesTooUniform);
        assert_eq!(uniform.reason.tone, Tone::Negative);

        // CV just under 0.15 is still too uniform; 0.15 is natural.
        let almost = like_consistency_factor(&posts(&[86, 114], &[0, 0]));
        assert_eq!(almost.points, 5);
        let edge = like_consistency_factor(&posts(&[85, 115], &[0, 0]));
        assert_eq!(edge.points, 20);

        let wild = like_consistency_factor(&posts(&[1, 1, 1, 1, 1, 1, 1, 1, 1, 500], &[0; 10]));
        assert_eq!(wild.points, 10);
        assert_eq!(wild.reason.key, ReasonKey::LikesErratic);

        let none = like_consistency_factor(&uniform_posts(4, 0, 0));
        assert_eq!(none.points, 5);
        assert_eq!(none.reason.key, ReasonKey::LikesNone);
    }

    // ------------------------------------------------------------ comments

    #[test]
    fn comment_quality_bands() {
        let points = |likes: u64, comments: u64| {
            comment_quality_factor(&posts(&[likes], &[comments])).points
        };
        // < 0.3% → 0
        assert_eq!(points(10_000, 29), 0);
        // 0.3% → 8, 1% → 20, scaling in between
        assert_eq!(points(10_000, 30), 8);
        assert_eq!(points(10_000, 65), 14);
        assert_eq!(points(10_000, 99), 20);
        // 1-5% → 20
        assert_eq!(points(10_000, 100), 20);
        assert_eq!(points(10_000, 500), 20);
        // > 5% → 15
        assert_eq!(points(10_000, 501), 15);
        // No likes at all.
        assert_eq!(points(0, 0), 0);
        assert_eq!(points(0, 7), 15);

        let f = comment_quality_factor(&posts(&[1_000], &[1]));
        assert_eq!(f.reason.key, ReasonKey::CommentsVeryLow);
        assert_eq!(f.reason.value, Some(0.1));
        let f = comment_quality_factor(&posts(&[1_000], &[5]));
        assert_eq!(f.reason.key, ReasonKey::CommentsLow);
        let f = comment_quality_factor(&posts(&[1_000], &[20]));
        assert_eq!(f.reason.key, ReasonKey::CommentsHealthy);
        let f = comment_quality_factor(&posts(&[1_000], &[90]));
        assert_eq!(f.reason.key, ReasonKey::CommentsHigh);
    }

    #[test]
    fn comment_ratio_uses_totals_across_posts() {
        // 2 comments on 200 likes overall = 1%.
        let f = comment_quality_factor(&posts(&[100, 100], &[2, 0]));
        assert_eq!(f.points, 20);
    }

    // ------------------------------------------------------------ growth

    #[test]
    fn growth_is_neutral_with_fewer_than_two_snapshots() {
        for s in [vec![], snaps(&[(date!(2026 - 12 - 01), 1_000)])] {
            let f = growth_factor(&s);
            assert_eq!(f.points, 15);
            assert_eq!(f.reason.key, ReasonKey::GrowthUnknown);
        }
        // Duplicate dates count once.
        let s = snaps(&[
            (date!(2026 - 12 - 01), 1_000),
            (date!(2026 - 12 - 01), 5_000),
        ]);
        assert_eq!(growth_factor(&s).points, 15);
    }

    #[test]
    fn growth_up_to_ten_percent_a_day_is_steady() {
        let s = snaps(&[
            (date!(2026 - 11 - 29), 10_000),
            (date!(2026 - 11 - 30), 11_000),
            (date!(2026 - 12 - 01), 10_500),
        ]);
        assert!(approx(largest_daily_jump(&s).unwrap(), 10.0));
        let f = growth_factor(&s);
        assert_eq!(f.points, 20);
        assert_eq!(f.reason.key, ReasonKey::GrowthSteady);
    }

    #[test]
    fn growth_spikes_lose_points_down_to_zero_at_fifty_percent() {
        let jump = |pct: u64| {
            let s = snaps(&[
                (date!(2026 - 11 - 30), 10_000),
                (date!(2026 - 12 - 01), 10_000 + pct * 100),
            ]);
            growth_factor(&s)
        };
        assert_eq!(jump(30).points, 10);
        assert_eq!(jump(20).points, 15);
        assert_eq!(jump(50).points, 0);
        assert_eq!(jump(90).points, 0);
        let f = jump(30);
        assert_eq!(f.reason.key, ReasonKey::GrowthSpike);
        assert_eq!(f.reason.text, "Followers jumped 30% in a single day");
        assert_eq!(f.reason.value, Some(30.0));
    }

    #[test]
    fn growth_over_a_gap_is_spread_over_the_days() {
        // +30% over 3 days = 10%/day → steady.
        let s = snaps(&[
            (date!(2026 - 11 - 27), 10_000),
            (date!(2026 - 11 - 30), 13_000),
        ]);
        assert!(approx(largest_daily_jump(&s).unwrap(), 10.0));
        assert_eq!(growth_factor(&s).points, 20);
    }

    #[test]
    fn follower_drops_and_zero_baselines_are_not_jumps() {
        let s = snaps(&[
            (date!(2026 - 11 - 28), 0),
            (date!(2026 - 11 - 29), 5_000),
            (date!(2026 - 11 - 30), 2_000),
        ]);
        assert!(approx(largest_daily_jump(&s).unwrap(), 0.0));
        // Unsorted input is fine.
        let s = snaps(&[
            (date!(2026 - 12 - 01), 15_000),
            (date!(2026 - 11 - 30), 10_000),
        ]);
        assert!(approx(largest_daily_jump(&s).unwrap(), 50.0));
    }

    // ------------------------------------------------------------ follow ratio

    #[test]
    fn follow_ratio_penalties() {
        assert_eq!(follow_ratio_factor(1_000, 1_500).points, 0);
        assert_eq!(follow_ratio_factor(1_000, 1_501).points, -5);
        assert_eq!(follow_ratio_factor(1_000, 3_000).points, -5);
        assert_eq!(follow_ratio_factor(1_000, 3_001).points, -10);
        let f = follow_ratio_factor(1_000, 4_000);
        assert_eq!(f.max, 0);
        assert_eq!(f.reason.key, ReasonKey::FollowRatioVeryHigh);
        assert_eq!(f.reason.value, Some(4.0));
        assert_eq!(
            follow_ratio_factor(1_000, 100).reason.key,
            ReasonKey::FollowRatioOk
        );
    }

    // ------------------------------------------------------------ totals

    #[test]
    fn a_healthy_account_scores_high() {
        // 10k followers, ~4% engagement, natural likes, 2% comments, steady growth.
        let p = natural_posts(400);
        let s = snaps(&[
            (date!(2026 - 11 - 30), 9_900),
            (date!(2026 - 12 - 01), 10_000),
        ]);
        let r = compute(&input(10_000, 400, &p, &s));
        assert!(!r.insufficient_data);
        assert_eq!(r.score, 100);
        assert_eq!(r.band, Band::High);
        assert_eq!(r.posts_used, 10);
        assert_eq!(r.factors.len(), 5);
        assert_eq!(factor(&r, FactorKey::Engagement).points, 40);
        assert_eq!(factor(&r, FactorKey::LikeConsistency).points, 20);
        assert_eq!(factor(&r, FactorKey::CommentQuality).points, 20);
        assert_eq!(factor(&r, FactorKey::GrowthSanity).points, 20);
        assert_eq!(factor(&r, FactorKey::FollowRatio).points, 0);
        assert!(r.reasons.iter().all(|r| r.tone == Tone::Positive));
    }

    #[test]
    fn a_new_healthy_account_without_history_scores_95() {
        let p = natural_posts(400);
        let r = compute(&input(10_000, 400, &p, &[]));
        assert_eq!(r.score, 95);
        assert_eq!(r.reasons[0].key, ReasonKey::GrowthUnknown, "neutral first");
    }

    #[test]
    fn bought_followers_score_low_with_reasons_first() {
        // 40k followers, 0.5% engagement, 0.2% comments, follows 2x followers.
        let likes = [150, 220, 180, 260, 200, 170, 240, 190, 210, 230];
        let comments = [0, 1, 0, 0, 1, 0, 0, 1, 0, 0];
        let p = posts(&likes, &comments);
        let r = compute(&input(40_000, 80_000, &p, &[]));
        // engagement 0.52% of 2% → 10; likes natural 20; comments 0; growth 15; ratio -5
        assert_eq!(factor(&r, FactorKey::Engagement).points, 10);
        assert_eq!(factor(&r, FactorKey::CommentQuality).points, 0);
        assert_eq!(factor(&r, FactorKey::FollowRatio).points, -5);
        assert_eq!(r.score, 40);
        assert_eq!(r.band, Band::Low);
        assert_eq!(r.reasons[0].tone, Tone::Negative);
        assert_eq!(r.reasons.last().unwrap().tone, Tone::Positive);
    }

    #[test]
    fn the_total_is_clamped_to_zero() {
        // Zero likes and comments, a 90% spike, following 10x: 0 + 5 + 0 + 0 - 10 < 0.
        let p = uniform_posts(5, 0, 0);
        let s = snaps(&[
            (date!(2026 - 11 - 30), 1_000),
            (date!(2026 - 12 - 01), 1_900),
        ]);
        let r = compute(&input(1_900, 19_000, &p, &s));
        let sum: i32 = r.factors.iter().map(|f| f.points).sum();
        assert!(sum < 0, "{sum}");
        assert_eq!(r.score, 0);
        assert_eq!(r.band, Band::Low);
    }

    #[test]
    fn bands_from_score() {
        assert_eq!(Band::for_score(100), Band::High);
        assert_eq!(Band::for_score(75), Band::High);
        assert_eq!(Band::for_score(74), Band::Medium);
        assert_eq!(Band::for_score(50), Band::Medium);
        assert_eq!(Band::for_score(49), Band::Low);
        assert_eq!(Band::for_score(0), Band::Low);
    }

    #[test]
    fn serializes_with_stable_snake_case_keys() {
        let p = natural_posts(400);
        let r = compute(&input(10_000, 400, &p, &[]));
        let json = serde_json::to_value(&r).unwrap();
        assert_eq!(json["band"], "high");
        assert_eq!(json["factors"][0]["key"], "engagement");
        assert_eq!(json["factors"][0]["max"], 40);
        assert!(json["reasons"][0]["key"].is_string());
        assert!(json["reasons"][0]["tone"].is_string());
        let back: Realness = serde_json::from_value(json).unwrap();
        assert_eq!(back, r);
        for key in ReasonKey::ALL {
            let s = serde_json::to_value(key).unwrap();
            assert!(
                s.as_str()
                    .unwrap()
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_')
            );
        }
    }

    #[test]
    fn copy_has_no_em_dashes() {
        let p = natural_posts(400);
        let r = compute(&input(10_000, 40_000, &p, &[]));
        for reason in &r.reasons {
            assert!(!reason.text.contains('\u{2014}'));
        }
    }
}
