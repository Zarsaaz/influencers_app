//! Buying Sparks and passes (SPEC §6, §7): payment methods, checkout input and who may
//! buy what.

use crate::catalog::{self, Product};
use crate::role::Role;
use crate::validation::ValidationErrors;

/// How the buyer pays (`orders.method`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaymentMethod {
    JazzCash,
    Easypaisa,
    Card,
}

impl PaymentMethod {
    pub const ALL: [Self; 3] = [Self::JazzCash, Self::Easypaisa, Self::Card];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::JazzCash => "jazzcash",
            Self::Easypaisa => "easypaisa",
            Self::Card => "card",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::JazzCash => "JazzCash",
            Self::Easypaisa => "easypaisa",
            Self::Card => "Debit/credit card",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.as_str() == raw)
    }
}

/// `orders.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrderStatus {
    Pending,
    Paid,
    Failed,
    Cancelled,
}

impl OrderStatus {
    pub const ALL: [Self; 4] = [Self::Pending, Self::Paid, Self::Failed, Self::Cancelled];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Paid => "paid",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

/// `POST /billing/checkout` as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheckoutInput {
    pub product: String,
    pub method: String,
}

/// A checkout with a known product and method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checkout {
    pub product: &'static Product,
    pub method: PaymentMethod,
}

impl CheckoutInput {
    pub fn validate(&self) -> Result<Checkout, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let product = catalog::product(self.product.trim());
        if product.is_none() {
            errors.push(
                "product",
                "Choose a product: spark_5, spark_15, brand_pass or creator_pass.",
            );
        }
        let method = PaymentMethod::parse(self.method.trim());
        if method.is_none() {
            errors.push(
                "method",
                "Choose a payment method: jazzcash, easypaisa or card.",
            );
        }
        match (product, method) {
            (Some(product), Some(method)) => Ok(Checkout { product, method }),
            _ => Err(errors),
        }
    }
}

/// Brands buy Spark packs and the Brand Pass, creators the Creator Pass, admins nothing.
pub fn may_buy(role: Role, product: &Product) -> bool {
    role != Role::Admin && product.buyer == role
}

/// The products `role` may buy, in catalog order.
pub fn products_for(role: Role) -> Vec<Product> {
    catalog::PRODUCTS
        .iter()
        .filter(|product| may_buy(role, product))
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(product: &str, method: &str) -> CheckoutInput {
        CheckoutInput {
            product: product.into(),
            method: method.into(),
        }
    }

    #[test]
    fn checkout_input_needs_known_values() {
        let ok = input(" spark_5 ", "jazzcash").validate().unwrap();
        assert_eq!(ok.product.id, "spark_5");
        assert_eq!(ok.method, PaymentMethod::JazzCash);

        let errors = input("gold", "bitcoin").validate().unwrap_err();
        assert!(errors.message_for("product").is_some());
        assert!(errors.message_for("method").is_some());
        let errors = input("", "card").validate().unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(input("SPARK_5", "card").validate().is_err());
        assert!(input("spark_5", "JazzCash").validate().is_err());
    }

    #[test]
    fn who_may_buy_what() {
        let ids = |role| -> Vec<&str> { products_for(role).iter().map(|p| p.id).collect() };
        assert_eq!(ids(Role::Brand), ["spark_5", "spark_15", "brand_pass"]);
        assert_eq!(ids(Role::Creator), ["creator_pass"]);
        assert!(ids(Role::Admin).is_empty());
        let creator_pass = catalog::product("creator_pass").unwrap();
        assert!(!may_buy(Role::Brand, creator_pass));
        assert!(may_buy(Role::Creator, creator_pass));
    }

    #[test]
    fn enums_round_trip() {
        for method in PaymentMethod::ALL {
            assert_eq!(PaymentMethod::parse(method.as_str()), Some(method));
            assert!(!method.label().is_empty());
        }
        for status in OrderStatus::ALL {
            assert_eq!(OrderStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(OrderStatus::parse("refunded"), None);
    }
}
