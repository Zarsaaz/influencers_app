//! Instagram sync: fetch the profile and recent media, store them, take today's
//! snapshot and recompute Real-ness. Used by the OAuth callback, `POST
//! /me/instagram/refresh` and the `instagram_sync` job.

use std::time::Duration;

use domain::calendar::karachi_date;
use domain::realness::{self, Post, Realness, Snapshot};
use integrations::{InstagramMedia, InstagramProfile, InstagramProvider, ProviderError};
use secrecy::SecretString;
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::crypto::{CryptoError, instagram_token_aad};
use crate::repo;
use crate::state::AppState;

/// Upper bound for one provider call (each HTTP request also has its own timeout).
pub const CALL_TIMEOUT: Duration = Duration::from_secs(12);
/// Tokens closer than this to expiry are refreshed before syncing.
pub const REFRESH_WITHIN: time::Duration = time::Duration::days(7);
/// Days of snapshots used for growth and the stats chart.
pub const HISTORY_DAYS: i64 = 90;
/// Largest engagement rate `numeric(6,3)` can hold.
const MAX_STORED_ER: f64 = 999.999;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error(transparent)]
    Provider(#[from] ProviderError),
    #[error("Instagram {0} timed out")]
    Timeout(&'static str),
    #[error("no Instagram account or token stored")]
    NoToken,
    #[error("stored token unusable: {0}")]
    Crypto(#[from] CryptoError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

impl SyncError {
    /// What the creator sees (`instagram.sync_error`). Never contains secrets.
    pub fn user_message(&self) -> &'static str {
        match self {
            Self::Provider(ProviderError::Rejected(_)) => {
                "Instagram access expired or was removed. Sign in with Instagram again to reconnect."
            }
            Self::NoToken | Self::Crypto(_) => {
                "We lost access to your Instagram. Sign in with Instagram again to reconnect."
            }
            Self::Provider(ProviderError::Unavailable(_)) | Self::Timeout(_) => {
                "Instagram did not respond. We will try again soon."
            }
            Self::Provider(ProviderError::InvalidResponse(_)) => {
                "Instagram sent data we could not read. We will try again soon."
            }
            Self::Database(_) => "Syncing failed on our side. We will try again soon.",
        }
    }
}

/// Runs a provider call with [`CALL_TIMEOUT`].
pub async fn timed<T>(
    what: &'static str,
    call: impl Future<Output = Result<T, ProviderError>>,
) -> Result<T, SyncError> {
    tokio::time::timeout(CALL_TIMEOUT, call)
        .await
        .map_err(|_| SyncError::Timeout(what))?
        .map_err(SyncError::from)
}

/// Profile plus (maybe) media. A media failure is not fatal: the profile and snapshot
/// still update and the error is shown as `sync_error`.
pub struct Fetched {
    pub profile: InstagramProfile,
    pub media: Result<Vec<InstagramMedia>, SyncError>,
}

pub async fn fetch(
    provider: &dyn InstagramProvider,
    token: &SecretString,
) -> Result<Fetched, SyncError> {
    let profile = timed("profile", provider.fetch_profile(token)).await?;
    let media = timed("media", provider.fetch_media(token)).await;
    Ok(Fetched { profile, media })
}

/// Stores `media` (when fetched), takes today's snapshot and recomputes Real-ness from
/// the stored posts and follower history. The profile row must already be up to date.
pub async fn store_media_and_score(
    conn: &mut PgConnection,
    user_id: Uuid,
    profile: &InstagramProfile,
    media: Option<&[InstagramMedia]>,
    now: OffsetDateTime,
) -> Result<Realness, sqlx::Error> {
    if let Some(media) = media {
        repo::instagram::replace_media(&mut *conn, user_id, media).await?;
    }
    let posts: Vec<Post> = repo::instagram::post_stats(&mut *conn, user_id)
        .await?
        .into_iter()
        .map(|p| Post {
            likes: u64::try_from(p.like_count).unwrap_or(0),
            comments: u64::try_from(p.comments_count).unwrap_or(0),
            posted_at: p.posted_at,
        })
        .collect();
    let today = karachi_date(now);
    let history =
        repo::instagram::follower_history(&mut *conn, user_id, history_start(today)).await?;
    let realness = score(profile, &posts, &history, today, now);

    let used = realness::usable_posts(&posts, now);
    let (avg_likes, avg_comments) = averages(&used);
    let engagement_rate = stored_er(realness.engagement_rate);
    repo::instagram::upsert_snapshot(
        &mut *conn,
        user_id,
        &repo::instagram::SnapshotWrite {
            taken_on: today,
            followers_count: repo::instagram::count(profile.followers_count),
            follows_count: repo::instagram::count(profile.follows_count),
            media_count: repo::instagram::count(profile.media_count),
            avg_likes,
            avg_comments,
            engagement_rate,
            realness: i16::from(realness.score),
        },
    )
    .await?;
    let breakdown = serde_json::to_value(&realness).unwrap_or(serde_json::Value::Null);
    repo::instagram::set_realness(
        &mut *conn,
        user_id,
        i16::from(realness.score),
        &breakdown,
        engagement_rate,
    )
    .await?;
    Ok(realness)
}

/// First day of the snapshot window ending `today`.
pub fn history_start(today: Date) -> Date {
    today - time::Duration::days(HISTORY_DAYS - 1)
}

/// Real-ness from stored posts and follower history, with today's follower count
/// standing in for today's snapshot.
pub fn score(
    profile: &InstagramProfile,
    posts: &[Post],
    history: &[(Date, i32)],
    today: Date,
    now: OffsetDateTime,
) -> Realness {
    let mut snapshots: Vec<Snapshot> = history
        .iter()
        .filter(|(day, _)| *day != today)
        .map(|&(taken_on, followers)| Snapshot {
            taken_on,
            followers: u64::try_from(followers).unwrap_or(0),
        })
        .collect();
    snapshots.push(Snapshot {
        taken_on: today,
        followers: profile.followers_count,
    });
    realness::compute(&realness::Input {
        followers: profile.followers_count,
        follows: profile.follows_count,
        posts,
        snapshots: &snapshots,
        now,
    })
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
    (
        (likes * 100.0).round() / 100.0,
        (comments * 100.0).round() / 100.0,
    )
}

/// Rounded to 3 decimals and clamped to what `numeric(6,3)` stores.
fn stored_er(er: f64) -> f64 {
    ((er * 1000.0).round() / 1000.0).clamp(0.0, MAX_STORED_ER)
}

/// What a sync did.
#[derive(Debug, Clone)]
pub struct SyncOutcome {
    pub realness: Realness,
    pub token_refreshed: bool,
    /// Set when media could not be fetched (the profile still synced).
    pub partial_error: Option<String>,
}

/// Re-syncs a stored account: refreshes the token when it expires within 7 days,
/// fetches profile + media, stores everything and records `sync_error` on failure.
pub async fn sync_user(state: &AppState, user_id: Uuid) -> Result<SyncOutcome, SyncError> {
    let result = sync_user_inner(state, user_id).await;
    if let Err(error) = &result {
        tracing::warn!(user_id = %user_id, %error, "instagram sync failed");
        if !matches!(error, SyncError::Database(_)) {
            repo::instagram::record_sync_error(&state.db, user_id, error.user_message()).await?;
        }
    }
    result
}

async fn sync_user_inner(state: &AppState, user_id: Uuid) -> Result<SyncOutcome, SyncError> {
    let stored = repo::instagram::stored_token(&state.db, user_id)
        .await?
        .ok_or(SyncError::NoToken)?;
    let encrypted = stored.access_token_enc.ok_or(SyncError::NoToken)?;
    let aad = instagram_token_aad(user_id);
    let mut token = state.token_cipher.decrypt(&encrypted, &aad)?;

    let now = OffsetDateTime::now_utc();
    let mut token_refreshed = false;
    if stored
        .token_expires_at
        .is_none_or(|expires| expires < now + REFRESH_WITHIN)
    {
        let refreshed = timed("token refresh", state.instagram.refresh_token(&token)).await?;
        let expires_at = refreshed
            .expires_in
            .and_then(|d| time::Duration::try_from(d).ok())
            .map(|d| now + d);
        let encrypted = state.token_cipher.encrypt(&refreshed.access_token, &aad)?;
        repo::instagram::set_token(&state.db, user_id, &encrypted, expires_at).await?;
        token = refreshed.access_token;
        token_refreshed = true;
    }

    let fetched = fetch(state.instagram.as_ref(), &token).await?;
    let partial_error = fetched
        .media
        .as_ref()
        .err()
        .map(|e| e.user_message().to_owned());

    let mut tx = state.db.begin().await?;
    repo::instagram::release_username(
        &mut *tx,
        &fetched.profile.username,
        &fetched.profile.user_id,
    )
    .await?;
    repo::instagram::update_profile(&mut *tx, user_id, &fetched.profile).await?;
    let realness = store_media_and_score(
        &mut tx,
        user_id,
        &fetched.profile,
        fetched.media.as_deref().ok(),
        now,
    )
    .await?;
    repo::instagram::finish_sync(&mut *tx, user_id, partial_error.as_deref()).await?;
    tx.commit().await?;
    tracing::info!(user_id = %user_id, realness = realness.score, token_refreshed, "instagram synced");
    Ok(SyncOutcome {
        realness,
        token_refreshed,
        partial_error,
    })
}

#[cfg(test)]
mod tests {
    use integrations::AccountType;
    use time::macros::{date, datetime};

    use super::*;

    fn profile(followers: u64) -> InstagramProfile {
        InstagramProfile {
            user_id: "1".into(),
            username: "x".into(),
            name: None,
            account_type: AccountType::MediaCreator,
            profile_picture_url: None,
            followers_count: followers,
            follows_count: 100,
            media_count: 10,
            biography: None,
        }
    }

    #[test]
    fn todays_follower_count_replaces_todays_snapshot() {
        let now = datetime!(2026-12-02 12:00 UTC);
        let today = date!(2026 - 12 - 02);
        let posts: Vec<Post> = (0..5)
            .map(|i| Post {
                likes: 400 + i * 40,
                comments: 10,
                posted_at: now - time::Duration::days(2 + i64::try_from(i).unwrap()),
            })
            .collect();
        // Yesterday 10k, a stale 20k for today: the live 10.1k wins, so growth is steady.
        let history = [(date!(2026 - 12 - 01), 10_000), (today, 20_000)];
        let r = score(&profile(10_100), &posts, &history, today, now);
        let growth = r
            .factors
            .iter()
            .find(|f| f.key == realness::FactorKey::GrowthSanity)
            .unwrap();
        assert_eq!(growth.points, 20);
    }

    #[test]
    fn stored_engagement_fits_the_column() {
        assert!((stored_er(4.123_456) - 4.123).abs() < 1e-9);
        assert!((stored_er(5_000.0) - 999.999).abs() < 1e-9);
        assert!(stored_er(-1.0).abs() < 1e-9);
    }

    #[test]
    fn averages_round_to_cents() {
        let at = datetime!(2026-12-01 00:00 UTC);
        let posts = [
            Post {
                likes: 1,
                comments: 0,
                posted_at: at,
            },
            Post {
                likes: 2,
                comments: 1,
                posted_at: at,
            },
            Post {
                likes: 2,
                comments: 1,
                posted_at: at,
            },
        ];
        assert_eq!(averages(&posts), (1.67, 0.67));
        assert_eq!(averages(&[]), (0.0, 0.0));
    }

    #[test]
    fn history_covers_ninety_days() {
        assert_eq!(history_start(date!(2026 - 12 - 02)), date!(2026 - 09 - 04));
    }

    #[test]
    fn user_messages_never_echo_details() {
        let e = SyncError::Provider(ProviderError::Rejected("token IGQ-secret".into()));
        assert!(!e.user_message().contains("IGQ"));
        assert!(e.user_message().contains("Sign in with Instagram"));
    }
}
