//! Demo creators: mock-Instagram accounts (the same deterministic data the mock sign-in
//! produces), onboarded with rates, with 30 days of snapshots for charts and growth.
//!
//! Each creator also stores a mock access token, so signing in on the mock page with
//! the same username (and follower count) continues the seeded account, and the
//! `instagram_sync` job keeps it fresh.

use anyhow::Context as _;
use domain::calendar::karachi_date;
use domain::creator::{CreatorProfileFields, CreatorProfilePatch};
use domain::patch::Patch;
use domain::realness::{self, Post};
use integrations::instagram::{MockLogin, MockStyle};
use integrations::{
    AccountType, InstagramMedia, InstagramProfile, InstagramProvider, MockInstagramProvider,
};
use sqlx::PgConnection;
use time::{Date, Duration, OffsetDateTime};
use url::Url;
use uuid::Uuid;

use super::SeedError;
use crate::crypto::{TokenCipher, instagram_token_aad};
use crate::instagram;
use crate::repo;
use crate::repo::instagram::SnapshotWrite;
use crate::repo::passes::{NewPass, PassKind};

/// Days of follower history before today.
pub const HISTORY_DAYS: i64 = 30;
/// A one-day follower jump in the history (a viral post, or bought followers). Jumps
/// over 10% cost Real-ness growth points, which spreads the demo scores out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spike {
    pub days_ago: i64,
    /// Size of the jump in percent.
    pub jump_pct: f64,
}

const fn spike(days_ago: i64, jump_pct: f64) -> Spike {
    Spike { days_ago, jump_pct }
}

/// One demo creator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DemoCreator {
    pub username: &'static str,
    pub display_name: &'static str,
    pub niche: &'static str,
    pub city: &'static str,
    pub followers: u64,
    pub account_type: AccountType,
    pub style: MockStyle,
    pub bio: &'static str,
    /// Integer paisa.
    pub rate_reel: Option<i64>,
    pub rate_story: Option<i64>,
    pub rate_post: Option<i64>,
    pub paid_only: bool,
    /// Holds an active Creator Pass (search boost).
    pub creator_pass: bool,
    /// Follower growth per 30 days, in percent.
    pub monthly_growth_pct: f64,
    /// A one-day follower jump in the history, if any.
    pub spike: Option<Spike>,
    /// When the account was created (distinct per creator: drives `sort=newest`).
    pub joined_days_ago: i64,
}

impl DemoCreator {
    pub fn login(&self) -> Option<MockLogin> {
        MockLogin::new(self.username, self.followers, self.account_type, self.style)
    }
}

pub const DEMO_CREATORS: [DemoCreator; 12] = [
    DemoCreator {
        username: "ayesha.threads",
        display_name: "Ayesha Tariq",
        niche: "fashion",
        city: "lahore",
        followers: 14_800,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        bio: "Lawn, pret and everyday outfits from Lahore.\nDM for collabs.",
        rate_reel: Some(1_800_000),
        rate_story: Some(600_000),
        rate_post: Some(1_200_000),
        paid_only: true,
        creator_pass: true,
        monthly_growth_pct: 5.5,
        spike: Some(spike(9, 26.0)),
        joined_days_ago: 64,
    },
    DemoCreator {
        username: "karachi.chatkhara",
        display_name: "Hamza Siddiqui",
        niche: "food",
        city: "karachi",
        followers: 9_200,
        account_type: AccountType::Business,
        style: MockStyle::Natural,
        bio: "Burns Road to Boat Basin: honest food reviews from Karachi.",
        rate_reel: Some(1_200_000),
        rate_story: Some(400_000),
        rate_post: None,
        paid_only: false,
        creator_pass: false,
        monthly_growth_pct: 4.0,
        spike: None,
        joined_days_ago: 61,
    },
    DemoCreator {
        username: "mahnoor.glow",
        display_name: "Mahnoor Iqbal",
        niche: "skincare",
        city: "islamabad",
        followers: 27_500,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        bio: "Skincare that works in Pakistani weather. Dermatologist-approved routines.",
        rate_reel: Some(2_500_000),
        rate_story: Some(900_000),
        rate_post: Some(1_800_000),
        paid_only: true,
        creator_pass: true,
        monthly_growth_pct: 3.5,
        spike: Some(spike(16, 34.0)),
        joined_days_ago: 58,
    },
    DemoCreator {
        username: "gadget.wala.pk",
        display_name: "Usman Farooq",
        niche: "tech",
        city: "rawalpindi",
        followers: 6_100,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        bio: "Budget phones, earbuds and gadgets: unboxings in Urdu.",
        rate_reel: Some(900_000),
        rate_story: Some(300_000),
        rate_post: None,
        paid_only: false,
        creator_pass: false,
        monthly_growth_pct: 6.0,
        spike: Some(spike(7, 18.0)),
        joined_days_ago: 55,
    },
    DemoCreator {
        username: "lift.with.danish",
        display_name: "Danish Malik",
        niche: "fitness",
        city: "faisalabad",
        followers: 38_000,
        account_type: AccountType::MediaCreator,
        style: MockStyle::BoughtFollowers,
        bio: "Gym tips and transformations. Online coaching available.",
        rate_reel: Some(3_000_000),
        rate_story: None,
        rate_post: None,
        paid_only: true,
        creator_pass: false,
        monthly_growth_pct: 2.0,
        spike: Some(spike(12, 32.0)),
        joined_days_ago: 52,
    },
    DemoCreator {
        username: "northern.diaries",
        display_name: "Zainab Qureshi",
        niche: "travel",
        city: "peshawar",
        followers: 21_000,
        account_type: AccountType::Business,
        style: MockStyle::BotLikes,
        bio: "Hunza, Skardu and Swat road trips. Hidden gems up north.",
        rate_reel: Some(2_200_000),
        rate_story: Some(700_000),
        rate_post: None,
        paid_only: false,
        creator_pass: false,
        monthly_growth_pct: 3.0,
        spike: None,
        joined_days_ago: 49,
    },
    DemoCreator {
        username: "mama.ki.diary",
        display_name: "Sadia Hussain",
        niche: "parenting",
        city: "multan",
        followers: 4_700,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        bio: "Mom of two in Multan. Recipes, toys and real-life parenting.",
        rate_reel: None,
        rate_story: None,
        rate_post: Some(500_000),
        paid_only: false,
        creator_pass: false,
        monthly_growth_pct: 7.0,
        spike: None,
        joined_days_ago: 46,
    },
    DemoCreator {
        username: "hyderabad.gamer",
        display_name: "Ahmed Raza",
        niche: "gaming",
        city: "hyderabad",
        followers: 11_300,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        bio: "PUBG, Valorant and budget gaming setups.",
        rate_reel: Some(1_000_000),
        rate_story: None,
        rate_post: None,
        paid_only: true,
        creator_pass: false,
        monthly_growth_pct: 4.5,
        spike: Some(spike(20, 42.0)),
        joined_days_ago: 43,
    },
    DemoCreator {
        username: "hijab.by.hira",
        display_name: "Hira Shah",
        niche: "modest_wear",
        city: "lahore",
        followers: 17_900,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        bio: "Hijab styles, abayas and modest looks for every occasion.",
        rate_reel: Some(1_600_000),
        rate_story: Some(500_000),
        rate_post: Some(1_100_000),
        paid_only: true,
        creator_pass: false,
        monthly_growth_pct: 5.0,
        spike: None,
        joined_days_ago: 40,
    },
    DemoCreator {
        username: "sialkot.drives",
        display_name: "Bilal Chaudhry",
        niche: "automotive",
        city: "sialkot",
        followers: 8_400,
        account_type: AccountType::Business,
        style: MockStyle::Natural,
        bio: "Car and bike reviews, road trips and modding on a budget.",
        rate_reel: Some(1_100_000),
        rate_story: None,
        rate_post: None,
        paid_only: false,
        creator_pass: false,
        monthly_growth_pct: 3.0,
        spike: Some(spike(11, 30.0)),
        joined_days_ago: 37,
    },
    DemoCreator {
        username: "hassan.hasao",
        display_name: "Hassan Ali",
        niche: "comedy",
        city: "karachi",
        followers: 44_000,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        bio: "Desi family sketches every Friday.",
        rate_reel: Some(3_500_000),
        rate_story: Some(1_000_000),
        rate_post: None,
        paid_only: true,
        creator_pass: false,
        monthly_growth_pct: 4.0,
        spike: Some(spike(5, 22.0)),
        joined_days_ago: 34,
    },
    DemoCreator {
        username: "parhai.with.fatima",
        display_name: "Fatima Noor",
        niche: "education",
        city: "gujranwala",
        followers: 3_200,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        bio: "Study tips, MDCAT prep and scholarships for students.",
        rate_reel: None,
        rate_story: Some(200_000),
        rate_post: Some(400_000),
        paid_only: false,
        creator_pass: false,
        monthly_growth_pct: 8.0,
        spike: None,
        joined_days_ago: 31,
    },
];

/// A seeded (or already existing) demo creator.
#[derive(Debug, Clone)]
pub struct CreatorSummary {
    pub user_id: Uuid,
    pub username: &'static str,
    pub display_name: &'static str,
    pub niche: &'static str,
    pub city: &'static str,
    pub followers: u64,
    pub account_type: AccountType,
    pub style: MockStyle,
    pub realness: Option<i16>,
    pub creator_pass: bool,
    /// Created by this run (`false`: it already existed).
    pub created: bool,
}

/// Creates the demo creators that don't exist yet.
pub async fn seed(
    conn: &mut PgConnection,
    cipher: &TokenCipher,
    now: OffsetDateTime,
) -> Result<Vec<CreatorSummary>, SeedError> {
    // The mock provider only issues tokens here; its URLs are never used.
    let placeholder = Url::parse("http://localhost/").context("placeholder URL")?;
    let provider = MockInstagramProvider::new(placeholder.clone(), placeholder);
    let mut summaries = Vec::with_capacity(DEMO_CREATORS.len());
    for demo in &DEMO_CREATORS {
        let login = demo
            .login()
            .with_context(|| format!("demo creator {} is not a valid mock login", demo.username))?;
        let mut profile = MockInstagramProvider::profile_for(&login);
        profile.name = Some(demo.display_name.to_owned());
        profile.biography = Some(demo.bio.to_owned());

        let existing = repo::instagram::linked_account(&mut *conn, &profile.user_id).await?;
        let (user_id, created) = match existing {
            Some(linked) => (linked.user_id, false),
            None => (
                create(conn, cipher, &provider, demo, &login, &profile, now).await?,
                true,
            ),
        };
        let state = repo::seed::creator_state(&mut *conn, user_id).await?;
        summaries.push(CreatorSummary {
            user_id,
            username: demo.username,
            display_name: demo.display_name,
            niche: demo.niche,
            city: demo.city,
            followers: demo.followers,
            account_type: demo.account_type,
            style: demo.style,
            realness: state.realness,
            creator_pass: state.creator_pass,
            created,
        });
    }
    Ok(summaries)
}

async fn create(
    conn: &mut PgConnection,
    cipher: &TokenCipher,
    provider: &MockInstagramProvider,
    demo: &DemoCreator,
    login: &MockLogin,
    profile: &InstagramProfile,
    now: OffsetDateTime,
) -> Result<Uuid, SeedError> {
    let short = provider
        .exchange_code(&login.code())
        .await
        .context("mock code exchange")?;
    let token = provider
        .long_lived_token(&short.access_token)
        .await
        .context("mock long-lived token")?;
    let media = MockInstagramProvider::media_for(login, now);

    let user_id = Uuid::now_v7();
    let joined_at = now - Duration::days(demo.joined_days_ago);
    repo::seed::insert_creator_user(&mut *conn, user_id, joined_at).await?;
    repo::instagram::insert_creator_profile(&mut *conn, user_id, demo.display_name).await?;
    repo::users::insert_wallet(&mut *conn, user_id).await?;

    // The same rules as onboarding (PATCH /me/creator-profile).
    let blank = CreatorProfileFields {
        display_name: demo.display_name.to_owned(),
        niche: None,
        city: None,
        bio: None,
        rate_reel: None,
        rate_story: None,
        rate_post: None,
        paid_only: false,
    };
    let fields = CreatorProfilePatch {
        display_name: None,
        niche: Patch::Set(demo.niche.to_owned()),
        city: Patch::Set(demo.city.to_owned()),
        bio: Patch::Set(demo.bio.to_owned()),
        rate_reel_paisa: demo.rate_reel.map_or(Patch::Keep, Patch::Set),
        rate_story_paisa: demo.rate_story.map_or(Patch::Keep, Patch::Set),
        rate_post_paisa: demo.rate_post.map_or(Patch::Keep, Patch::Set),
        paid_only: Some(demo.paid_only),
    }
    .apply(&blank, false)
    .map_err(|errors| anyhow::anyhow!("demo creator {} is invalid: {errors:?}", demo.username))?;
    if !fields.is_complete() {
        return Err(anyhow::anyhow!("demo creator {} is not onboarded", demo.username).into());
    }
    let onboarded_at = joined_at + Duration::hours(2);
    repo::creators::update_profile(&mut *conn, user_id, &fields, Some(onboarded_at)).await?;

    let encrypted = cipher
        .encrypt(&token.access_token, &instagram_token_aad(user_id))
        .context("encrypt the mock token")?;
    let expires_at = token
        .expires_in
        .and_then(|d| Duration::try_from(d).ok())
        .map(|d| now + d);
    repo::instagram::upsert_account(&mut *conn, user_id, profile, &encrypted, expires_at).await?;

    write_history(conn, user_id, demo, profile, &media, now).await?;
    instagram::store_media_and_score(conn, user_id, profile, Some(&media), now).await?;
    repo::instagram::finish_sync(&mut *conn, user_id, None).await?;

    if demo.creator_pass {
        let starts_at = now - Duration::days(5);
        repo::passes::insert(
            &mut *conn,
            &NewPass {
                id: Uuid::now_v7(),
                user_id,
                kind: PassKind::CreatorPass,
                starts_at,
                ends_at: starts_at + Duration::days(30),
                order_id: None,
            },
        )
        .await?;
    }
    tracing::info!(user_id = %user_id, username = demo.username, "demo creator created");
    Ok(user_id)
}

/// Snapshots for the [`HISTORY_DAYS`] days before today. Today's snapshot (and the
/// stored Real-ness) come from [`instagram::store_media_and_score`] afterwards.
async fn write_history(
    conn: &mut PgConnection,
    user_id: Uuid,
    demo: &DemoCreator,
    profile: &InstagramProfile,
    media: &[InstagramMedia],
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    let today = karachi_date(now);
    let history = follower_history(demo, today);
    let posts: Vec<Post> = media
        .iter()
        .map(|m| Post {
            likes: m.like_count,
            comments: m.comments_count,
            posted_at: m.posted_at,
        })
        .collect();
    let current = instagram::score(profile, &posts, &history, today, now);
    let (avg_likes, avg_comments) = averages(&realness::usable_posts(&posts, now));
    let followers_now = to_f64(demo.followers).max(1.0);

    for (taken_on, followers) in history {
        let days_ago = (today - taken_on).whole_days();
        let scale = f64::from(followers) / followers_now;
        let wobble = |salt: &[u8], amount: f64| 1.0 + amount * noise(demo.username, days_ago, salt);
        let realness =
            i64::from(current.score) + rounded(2.0 * noise(demo.username, days_ago, b"realness"));
        let media_count = profile
            .media_count
            .saturating_sub(u64::try_from(days_ago / 3).unwrap_or(0));
        repo::instagram::upsert_snapshot(
            &mut *conn,
            user_id,
            &SnapshotWrite {
                taken_on,
                followers_count: followers,
                follows_count: repo::instagram::count(profile.follows_count),
                media_count: repo::instagram::count(media_count),
                avg_likes: round2(avg_likes * scale * wobble(b"likes", 0.06)),
                avg_comments: round2(avg_comments * scale * wobble(b"comments", 0.08)),
                engagement_rate: (current.engagement_rate * wobble(b"er", 0.06)).max(0.0),
                realness: i16::try_from(realness.clamp(0, 100)).unwrap_or(0),
            },
        )
        .await?;
    }
    Ok(())
}

/// Daily follower counts for the days before today, oldest first: steady growth with
/// a little noise, plus the bought-followers jump for suspicious accounts.
pub fn follower_history(demo: &DemoCreator, today: Date) -> Vec<(Date, i32)> {
    let current = to_f64(demo.followers);
    let monthly = 1.0 + demo.monthly_growth_pct / 100.0;
    (1..=HISTORY_DAYS)
        .rev()
        .map(|days_ago| {
            let mut followers = current / monthly.powf(to_f64_i(days_ago) / 30.0);
            if let Some(spike) = demo.spike
                && days_ago >= spike.days_ago
            {
                followers /= 1.0 + spike.jump_pct / 100.0;
            }
            followers *= 1.0 + 0.002 * noise(demo.username, days_ago, b"followers");
            let followers = i32::try_from(rounded(followers).max(0)).unwrap_or(i32::MAX);
            (today - Duration::days(days_ago), followers)
        })
        .collect()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "like and comment counts are far below 2^52"
)]
fn averages(posts: &[Post]) -> (f64, f64) {
    if posts.is_empty() {
        return (0.0, 0.0);
    }
    let n = posts.len() as f64;
    let likes = posts.iter().map(|p| p.likes as f64).sum::<f64>() / n;
    let comments = posts.iter().map(|p| p.comments as f64).sum::<f64>() / n;
    (likes, comments)
}

fn round2(value: f64) -> f64 {
    ((value * 100.0).round() / 100.0).max(0.0)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "demo values are small and finite; `as` saturates"
)]
fn rounded(value: f64) -> i64 {
    value.round() as i64
}

#[expect(
    clippy::cast_precision_loss,
    reason = "follower counts are far below 2^52"
)]
fn to_f64(n: u64) -> f64 {
    n as f64
}

#[expect(clippy::cast_precision_loss, reason = "day counts are tiny")]
fn to_f64_i(n: i64) -> f64 {
    n as f64
}

/// Deterministic noise in `[-1, 1]` for a creator, day and purpose (FNV-1a), so a
/// seeded history looks the same on every machine.
fn noise(username: &str, day: i64, salt: &[u8]) -> f64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in username
        .as_bytes()
        .iter()
        .chain(&day.to_le_bytes())
        .chain(salt)
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    to_f64(h >> 11) / to_f64(1 << 53) * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use domain::catalog;
    use time::macros::date;

    use super::*;

    #[test]
    fn demo_creators_are_valid_and_varied() {
        let usernames: HashSet<_> = DEMO_CREATORS.iter().map(|c| c.username).collect();
        assert_eq!(usernames.len(), DEMO_CREATORS.len());
        let joined: HashSet<_> = DEMO_CREATORS.iter().map(|c| c.joined_days_ago).collect();
        assert_eq!(joined.len(), DEMO_CREATORS.len(), "distinct join days");
        for creator in &DEMO_CREATORS {
            assert!(creator.login().is_some(), "{}", creator.username);
            assert!(
                creator.account_type.is_professional(),
                "{}",
                creator.username
            );
            assert!(catalog::is_niche(creator.niche), "{}", creator.niche);
            assert!(catalog::is_city(creator.city), "{}", creator.city);
            assert!(creator.joined_days_ago > HISTORY_DAYS);
        }
        let niches: HashSet<_> = DEMO_CREATORS.iter().map(|c| c.niche).collect();
        let cities: HashSet<_> = DEMO_CREATORS.iter().map(|c| c.city).collect();
        assert!(niches.len() >= 10 && cities.len() >= 8);
        assert_eq!(DEMO_CREATORS.iter().filter(|c| c.creator_pass).count(), 2);
        assert_eq!(
            DEMO_CREATORS
                .iter()
                .filter(|c| c.style != MockStyle::Natural)
                .count(),
            2
        );
    }

    #[test]
    fn histories_grow_steadily_except_for_the_spike() {
        let today = date!(2026 - 12 - 02);
        let steady = follower_history(&DEMO_CREATORS[1], today);
        assert_eq!(steady.len(), 30);
        assert_eq!(steady[0].0, date!(2026 - 11 - 02));
        assert_eq!(steady[29].0, date!(2026 - 12 - 01));
        let max_jump = steady
            .windows(2)
            .map(|w| f64::from(w[1].1 - w[0].1) / f64::from(w[0].1))
            .fold(0.0, f64::max);
        assert!(max_jump < 0.02, "{max_jump}");
        assert!(steady[29].1 > steady[0].1);

        let spiky = follower_history(&DEMO_CREATORS[4], today);
        let max_jump = spiky
            .windows(2)
            .map(|w| f64::from(w[1].1 - w[0].1) / f64::from(w[0].1))
            .fold(0.0, f64::max);
        assert!(max_jump > 0.25, "{max_jump}");
        // Deterministic.
        assert_eq!(spiky, follower_history(&DEMO_CREATORS[4], today));
    }

    #[test]
    fn noise_is_bounded_and_stable() {
        for day in 0..100 {
            let n = noise("x", day, b"s");
            assert!((-1.0..=1.0).contains(&n));
            assert!((n - noise("x", day, b"s")).abs() < f64::EPSILON);
        }
    }
}
