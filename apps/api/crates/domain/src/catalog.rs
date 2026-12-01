//! Fixed option lists served by `GET /options`: niches, cities, brand industries,
//! products (SPEC §6) and deliverable kinds. Keys are stable identifiers stored in the database; labels
//! are for display in English and Roman Urdu.

use serde::Serialize;

use crate::money::Paisa;
use crate::role::Role;

/// A selectable value with display labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct OptionItem {
    /// Stable key (what the API accepts and stores).
    #[cfg_attr(feature = "openapi", schema(example = "fashion"))]
    pub key: &'static str,
    #[cfg_attr(feature = "openapi", schema(example = "Fashion"))]
    pub label_en: &'static str,
    /// Roman Urdu.
    #[cfg_attr(feature = "openapi", schema(example = "Fashion"))]
    pub label_ur: &'static str,
}

const fn item(key: &'static str, label_en: &'static str, label_ur: &'static str) -> OptionItem {
    OptionItem {
        key,
        label_en,
        label_ur,
    }
}

pub const NICHES: [OptionItem; 15] = [
    item("fashion", "Fashion", "Fashion"),
    item("beauty", "Beauty", "Beauty"),
    item("skincare", "Skincare", "Skincare"),
    item("food", "Food", "Khana"),
    item("travel", "Travel", "Safar"),
    item("tech", "Tech", "Tech"),
    item("fitness", "Fitness", "Fitness"),
    item("lifestyle", "Lifestyle", "Lifestyle"),
    item("gaming", "Gaming", "Gaming"),
    item("education", "Education", "Taleem"),
    item("comedy", "Comedy", "Comedy"),
    item("parenting", "Parenting", "Parenting"),
    item("modest_wear", "Modest wear", "Modest wear"),
    item("automotive", "Cars and bikes", "Gaariyan aur bikes"),
    item("other", "Other", "Kuch aur"),
];

pub const CITIES: [OptionItem; 12] = [
    item("karachi", "Karachi", "Karachi"),
    item("lahore", "Lahore", "Lahore"),
    item("islamabad", "Islamabad", "Islamabad"),
    item("rawalpindi", "Rawalpindi", "Rawalpindi"),
    item("faisalabad", "Faisalabad", "Faisalabad"),
    item("multan", "Multan", "Multan"),
    item("peshawar", "Peshawar", "Peshawar"),
    item("quetta", "Quetta", "Quetta"),
    item("hyderabad", "Hyderabad", "Hyderabad"),
    item("sialkot", "Sialkot", "Sialkot"),
    item("gujranwala", "Gujranwala", "Gujranwala"),
    item("other", "Other city", "Koi aur shehar"),
];

/// What a brand sells (brand profile).
pub const INDUSTRIES: [OptionItem; 10] = [
    item("fashion", "Fashion and apparel", "Fashion aur kapray"),
    item(
        "beauty",
        "Beauty and personal care",
        "Beauty aur personal care",
    ),
    item("food_beverage", "Food and beverage", "Khana peena"),
    item("tech", "Tech and electronics", "Tech aur electronics"),
    item("education", "Education", "Taleem"),
    item("health_fitness", "Health and fitness", "Sehat aur fitness"),
    item("travel", "Travel and hospitality", "Safar aur hotels"),
    item("retail", "Retail and e-commerce", "Retail aur online store"),
    item("services", "Services", "Services"),
    item("other", "Other", "Kuch aur"),
];

pub const DELIVERABLE_KINDS: [OptionItem; 4] = [
    item("reel", "Reel", "Reel"),
    item("story", "Story", "Story"),
    item("post", "Post", "Post"),
    item("carousel", "Carousel", "Carousel"),
];

/// Whether `key` is one of [`NICHES`].
pub fn is_niche(key: &str) -> bool {
    NICHES.iter().any(|n| n.key == key)
}

/// Whether `key` is one of [`CITIES`].
pub fn is_city(key: &str) -> bool {
    CITIES.iter().any(|c| c.key == key)
}

/// Whether `key` is one of [`INDUSTRIES`].
pub fn is_industry(key: &str) -> bool {
    INDUSTRIES.iter().any(|i| i.key == key)
}

/// What a product gives the buyer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ProductKind {
    /// A pack of Sparks.
    Sparks,
    /// A 30-day pass (a Brand Pass also grants Sparks).
    Pass,
}

/// Something that can be bought (SPEC §6). Prices still need the owner's confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Product {
    #[cfg_attr(feature = "openapi", schema(example = "spark_5"))]
    pub id: &'static str,
    pub kind: ProductKind,
    /// Integer paisa.
    #[cfg_attr(feature = "openapi", schema(value_type = i64, example = 49_900))]
    pub price_paisa: Paisa,
    /// Sparks credited on purchase.
    pub sparks: i32,
    /// Pass length in days; `null` for Spark packs.
    #[cfg_attr(feature = "openapi", schema(required = true))]
    pub days: Option<i32>,
    /// Which role may buy it.
    #[cfg_attr(feature = "openapi", schema(value_type = String, example = "brand"))]
    pub buyer: Role,
    pub label_en: &'static str,
    pub label_ur: &'static str,
}

pub const PRODUCTS: [Product; 4] = [
    Product {
        id: "spark_5",
        kind: ProductKind::Sparks,
        price_paisa: Paisa::new(49_900),
        sparks: 5,
        days: None,
        buyer: Role::Brand,
        label_en: "5 Sparks",
        label_ur: "5 Sparks",
    },
    Product {
        id: "spark_15",
        kind: ProductKind::Sparks,
        price_paisa: Paisa::new(119_900),
        sparks: 15,
        days: None,
        buyer: Role::Brand,
        label_en: "15 Sparks",
        label_ur: "15 Sparks",
    },
    Product {
        id: "brand_pass",
        kind: ProductKind::Pass,
        price_paisa: Paisa::new(129_900),
        sparks: 10,
        days: Some(30),
        buyer: Role::Brand,
        label_en: "Brand Pass (30 days)",
        label_ur: "Brand Pass (30 din)",
    },
    Product {
        id: "creator_pass",
        kind: ProductKind::Pass,
        price_paisa: Paisa::new(29_900),
        sparks: 0,
        days: Some(30),
        buyer: Role::Creator,
        label_en: "Creator Pass (30 days)",
        label_ur: "Creator Pass (30 din)",
    },
];

/// The product with `id`, if any.
pub fn product(id: &str) -> Option<&'static Product> {
    PRODUCTS.iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn assert_unique_snake_keys(items: &[OptionItem]) {
        let keys: HashSet<_> = items.iter().map(|i| i.key).collect();
        assert_eq!(keys.len(), items.len(), "duplicate keys");
        for item in items {
            assert!(
                item.key.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{}",
                item.key
            );
            assert!(!item.label_en.is_empty() && !item.label_ur.is_empty());
        }
    }

    #[test]
    fn option_lists_have_unique_stable_keys() {
        assert_unique_snake_keys(&NICHES);
        assert_unique_snake_keys(&CITIES);
        assert_unique_snake_keys(&DELIVERABLE_KINDS);
        assert_unique_snake_keys(&INDUSTRIES);
        assert!(is_industry("food_beverage"));
        assert!(!is_industry("crypto"));
        assert!(INDUSTRIES.iter().all(|i| i.key.len() <= 60));
        assert!(is_niche("modest_wear"));
        assert!(!is_niche("Fashion"));
        assert!(is_city("lahore"));
        assert!(!is_city("london"));
        // Niche/city keys fit the database length limits.
        assert!(NICHES.iter().all(|n| n.key.len() <= 50));
        assert!(CITIES.iter().all(|c| c.key.len() <= 60));
    }

    #[test]
    fn deliverable_kinds_match_the_spec() {
        let keys: Vec<_> = DELIVERABLE_KINDS.iter().map(|k| k.key).collect();
        assert_eq!(keys, ["reel", "story", "post", "carousel"]);
    }

    #[test]
    fn products_match_the_spec() {
        let spark_5 = product("spark_5").unwrap();
        assert_eq!(spark_5.price_paisa, Paisa::new(49_900));
        assert_eq!(spark_5.sparks, 5);
        assert_eq!(product("spark_15").unwrap().price_paisa.as_i64(), 119_900);
        let brand_pass = product("brand_pass").unwrap();
        assert_eq!(brand_pass.sparks, 10);
        assert_eq!(brand_pass.days, Some(30));
        assert_eq!(brand_pass.buyer, Role::Brand);
        let creator_pass = product("creator_pass").unwrap();
        assert_eq!(creator_pass.buyer, Role::Creator);
        assert_eq!(creator_pass.price_paisa.as_i64(), 29_900);
        assert!(product("gold").is_none());
        assert!(PRODUCTS.iter().all(|p| p.price_paisa > Paisa::ZERO));
    }
}
