//! Demo brands: verified emails, filled-in profiles and Sparks. Every Spark goes
//! through the ledger, so `wallets.sparks = SUM(spark_ledger.delta)` holds.

use anyhow::Context as _;
use domain::Password;
use domain::brand::{BrandProfileFields, BrandProfilePatch};
use domain::catalog;
use domain::patch::Patch;
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::SeedError;
use crate::auth::password;
use crate::repo;
use crate::repo::passes::{NewPass, PassKind};
use crate::repo::sparks::{LedgerEntry, LedgerReason};

/// Password of every demo brand.
pub const DEMO_BRAND_PASSWORD: &str = "DealPakki-demo-1";
/// Ledger note on seeded Sparks.
pub const SEED_NOTE: &str = "demo seed";

/// One demo brand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DemoBrand {
    pub email: &'static str,
    pub brand_name: &'static str,
    pub website: &'static str,
    pub instagram_handle: &'static str,
    pub city: &'static str,
    pub industry: &'static str,
    pub about: &'static str,
    /// Sparks credited as `admin_adjust`.
    pub sparks: i32,
    /// An active Brand Pass (its 10 Sparks are credited as `pass_grant`).
    pub brand_pass: bool,
    /// Admin-verified badge.
    pub verified: bool,
}

pub const DEMO_BRANDS: [DemoBrand; 4] = [
    DemoBrand {
        email: "brand1@demo.pk",
        brand_name: "Noor Threads",
        website: "https://noorthreads.example",
        instagram_handle: "noorthreads.demo",
        city: "lahore",
        industry: "fashion",
        about: "Lawn, pret and festive wear, made in Lahore.\nWe work with fashion and modest-wear creators every season.",
        sparks: 10,
        brand_pass: true,
        verified: true,
    },
    DemoBrand {
        email: "brand2@demo.pk",
        brand_name: "Masala Box",
        website: "https://masalabox.example",
        instagram_handle: "masalabox.demo",
        city: "karachi",
        industry: "food_beverage",
        about: "Ready-to-cook desi spice kits delivered across Pakistan.",
        sparks: 5,
        brand_pass: false,
        verified: false,
    },
    DemoBrand {
        email: "brand3@demo.pk",
        brand_name: "Byte Bazaar",
        website: "https://bytebazaar.example",
        instagram_handle: "bytebazaar.demo",
        city: "islamabad",
        industry: "tech",
        about: "Phones, accessories and smart gadgets at honest prices.",
        sparks: 0,
        brand_pass: false,
        verified: false,
    },
    // A fresh brand with no deals yet and Sparks to spend: the clean slate for trying
    // the offer and campaign flows from the start.
    DemoBrand {
        email: "brand4@demo.pk",
        brand_name: "Glow Lab",
        website: "https://glowlab.example",
        instagram_handle: "glowlab.demo",
        city: "rawalpindi",
        industry: "beauty",
        about: "Skincare and halal beauty made for Pakistani weather.\nWe love honest, no-filter reviews.",
        sparks: 20,
        brand_pass: false,
        verified: false,
    },
];

/// A seeded (or already existing) demo brand.
#[derive(Debug, Clone)]
pub struct BrandSummary {
    pub user_id: Uuid,
    pub email: &'static str,
    pub brand_name: &'static str,
    pub sparks: i32,
    pub brand_pass: bool,
    pub verified: bool,
    /// Created by this run (`false`: it already existed).
    pub created: bool,
}

/// Creates the demo brands that don't exist yet.
pub async fn seed(
    conn: &mut PgConnection,
    now: OffsetDateTime,
) -> Result<Vec<BrandSummary>, SeedError> {
    let mut password_hash: Option<String> = None;
    let mut summaries = Vec::with_capacity(DEMO_BRANDS.len());
    for demo in &DEMO_BRANDS {
        let existing = repo::users::find_by_email_for_update(&mut *conn, demo.email).await?;
        let (user_id, created) = match existing {
            Some((id, role)) if role == "brand" => (id, false),
            Some((_, role)) => {
                return Err(SeedError::EmailInUse {
                    email: demo.email,
                    role,
                });
            }
            None => {
                let hash = if let Some(hash) = &password_hash {
                    hash.clone()
                } else {
                    let password = Password::parse(DEMO_BRAND_PASSWORD)
                        .map_err(|e| anyhow::anyhow!("demo password rejected: {e}"))?;
                    let hash = password::hash(password).await?;
                    password_hash = Some(hash.clone());
                    hash
                };
                (create(conn, demo, &hash, now).await?, true)
            }
        };
        let sparks = repo::profiles::wallet_sparks(&mut *conn, user_id)
            .await?
            .unwrap_or(0);
        let brand_pass = repo::passes::has_active(&mut *conn, user_id, PassKind::BrandPass).await?;
        let verified = repo::profiles::brand_profile(&mut *conn, user_id)
            .await?
            .is_some_and(|profile| profile.verified_at.is_some());
        summaries.push(BrandSummary {
            user_id,
            email: demo.email,
            brand_name: demo.brand_name,
            sparks,
            brand_pass,
            verified,
            created,
        });
    }
    Ok(summaries)
}

async fn create(
    conn: &mut PgConnection,
    demo: &DemoBrand,
    password_hash: &str,
    now: OffsetDateTime,
) -> Result<Uuid, SeedError> {
    let user_id = Uuid::now_v7();
    if !repo::users::insert_brand(&mut *conn, user_id, demo.email, password_hash).await? {
        return Err(anyhow::anyhow!("{} was taken while seeding", demo.email).into());
    }
    repo::users::mark_email_verified(&mut *conn, user_id).await?;
    repo::users::insert_brand_profile(&mut *conn, user_id, demo.brand_name).await?;

    // The same rules as PATCH /me/brand-profile.
    let blank = BrandProfileFields {
        brand_name: demo.brand_name.to_owned(),
        website: None,
        instagram_handle: None,
        city: None,
        industry: None,
        about: None,
    };
    let fields = BrandProfilePatch {
        brand_name: Patch::Keep,
        website: Patch::Set(demo.website.to_owned()),
        instagram_handle: Patch::Set(demo.instagram_handle.to_owned()),
        city: Patch::Set(demo.city.to_owned()),
        industry: Patch::Set(demo.industry.to_owned()),
        about: Patch::Set(demo.about.to_owned()),
    }
    .apply(&blank)
    .map_err(|errors| anyhow::anyhow!("demo brand {} is invalid: {errors:?}", demo.email))?;
    repo::brands::update_profile(&mut *conn, user_id, &fields).await?;
    if demo.verified {
        repo::brands::mark_verified(&mut *conn, user_id).await?;
    }

    repo::users::insert_wallet(&mut *conn, user_id).await?;
    if demo.sparks != 0 {
        repo::sparks::record(
            conn,
            &LedgerEntry {
                user_id,
                delta: demo.sparks,
                reason: LedgerReason::AdminAdjust,
                reference: None,
                note: Some(SEED_NOTE),
            },
        )
        .await?;
    }
    if demo.brand_pass {
        let pass_id = Uuid::now_v7();
        let starts_at = now - Duration::days(2);
        repo::passes::insert(
            &mut *conn,
            &NewPass {
                id: pass_id,
                user_id,
                kind: PassKind::BrandPass,
                starts_at,
                ends_at: starts_at + Duration::days(30),
                order_id: None,
            },
        )
        .await?;
        let granted = catalog::product("brand_pass")
            .map(|product| product.sparks)
            .context("brand_pass product")?;
        repo::sparks::record(
            conn,
            &LedgerEntry {
                user_id,
                delta: granted,
                reason: LedgerReason::PassGrant,
                reference: Some(("pass", pass_id)),
                note: Some(SEED_NOTE),
            },
        )
        .await?;
    }
    tracing::info!(user_id = %user_id, "demo brand created");
    Ok(user_id)
}

#[cfg(test)]
mod tests {
    use domain::Password;

    use super::*;

    #[test]
    fn demo_brands_pass_the_profile_rules() {
        assert!(Password::parse(DEMO_BRAND_PASSWORD).is_ok());
        assert!(Password::parse(super::super::DEFAULT_ADMIN_PASSWORD).is_ok());
        for demo in &DEMO_BRANDS {
            assert!(domain::Email::parse(demo.email).is_ok());
            let blank = BrandProfileFields {
                brand_name: demo.brand_name.to_owned(),
                website: None,
                instagram_handle: None,
                city: None,
                industry: None,
                about: None,
            };
            let fields = BrandProfilePatch {
                brand_name: Patch::Set(demo.brand_name.to_owned()),
                website: Patch::Set(demo.website.to_owned()),
                instagram_handle: Patch::Set(demo.instagram_handle.to_owned()),
                city: Patch::Set(demo.city.to_owned()),
                industry: Patch::Set(demo.industry.to_owned()),
                about: Patch::Set(demo.about.to_owned()),
            }
            .apply(&blank)
            .unwrap();
            assert_eq!(fields.website.as_deref(), Some(demo.website));
        }
        assert_eq!(DEMO_BRANDS.iter().filter(|b| b.brand_pass).count(), 1);
    }
}
