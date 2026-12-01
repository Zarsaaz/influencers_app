//! `POST /api/v1/payments/jazzcash/return` (SPEC §7) with `PAYMENT_PROVIDER=live` and
//! test merchant credentials: verification, idempotency and the audit trail.

mod common;

use axum::http::StatusCode;
use common::{
    APP_ORIGIN, ApiRequest, JAZZCASH_MERCHANT_ID, JAZZCASH_SALT, TestApp, live_payments_config,
    spawn_app, spawn_app_with_config,
};
use integrations::payments::jazzcash::{secure_hash, txn_ref};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

const RETURN: &str = "/api/v1/payments/jazzcash/return";

/// The fields JazzCash posts back for `order_id`, signed with the test salt.
fn signed_return(order_id: Uuid, amount: i64, overrides: &[(&str, &str)]) -> Vec<(String, String)> {
    let reference = txn_ref(order_id);
    let amount = amount.to_string();
    let order = order_id.to_string();
    let mut fields: Vec<(String, String)> = [
        ("pp_Amount", amount.as_str()),
        ("pp_AuthCode", ""),
        ("pp_BankID", ""),
        ("pp_BillReference", reference.as_str()),
        ("pp_Language", "EN"),
        ("pp_MerchantID", JAZZCASH_MERCHANT_ID),
        ("pp_ResponseCode", "000"),
        (
            "pp_ResponseMessage",
            "Thank you for Using JazzCash, your transaction was successful.",
        ),
        ("pp_RetreivalReferenceNo", "201202150512"),
        ("pp_TxnCurrency", "PKR"),
        ("pp_TxnDateTime", "20261202150000"),
        ("pp_TxnRefNo", reference.as_str()),
        ("pp_TxnType", "MWALLET"),
        ("pp_Version", "1.1"),
        ("ppmpf_1", order.as_str()),
    ]
    .iter()
    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
    .collect();
    for (name, value) in overrides {
        match fields.iter_mut().find(|(k, _)| k == name) {
            Some(slot) => (*value).clone_into(&mut slot.1),
            None => fields.push(((*name).to_owned(), (*value).to_owned())),
        }
    }
    let hash = secure_hash(JAZZCASH_SALT, &fields);
    fields.push(("pp_SecureHash".to_owned(), hash));
    fields
}

async fn summary(app: &TestApp, token: &str) -> Value {
    app.call(ApiRequest::get("/api/v1/billing/summary").cookie(token))
        .await
        .json()
}

async fn live_app_with_order(db: PgPool, product: &str) -> (TestApp, common::SignedIn, Uuid) {
    let app = spawn_app_with_config(db, live_payments_config()).await;
    let brand = app.verified_brand("jazz").await;
    let (order_id, _) = app.start_checkout(&brand.token, product).await;
    (app, brand, order_id)
}

#[track_caller]
fn assert_billing_redirect(res: &common::TestResponse, order_id: Uuid) {
    assert_eq!(
        res.status,
        StatusCode::SEE_OTHER,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    assert_eq!(
        res.header("location"),
        Some(format!("{APP_ORIGIN}/brand/billing?order={order_id}").as_str())
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_verified_return_credits_once(db: PgPool) {
    let (app, brand, order_id) = live_app_with_order(db, "spark_5").await;
    let fields = signed_return(order_id, 49_900, &[]);

    // Posted by the browser from JazzCash: no session, no Origin.
    let res = app.post_form(RETURN, &fields).await;
    assert_billing_redirect(&res, order_id);
    assert_eq!(summary(&app, &brand.token).await["sparks"], 5);
    assert_eq!(app.order_status(order_id).await, "paid");
    let txn: String = sqlx::query_scalar("SELECT provider_txn_id FROM orders WHERE id = $1")
        .bind(order_id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(txn, format!("jazzcash_{}", txn_ref(order_id)));
    let (signature_ok, payload): (bool, Value) =
        sqlx::query_as("SELECT signature_ok, payload FROM payment_events WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert!(signature_ok);
    assert_eq!(payload["pp_ResponseCode"], "000");
    assert_eq!(payload["ppmpf_1"], order_id.to_string());

    // JazzCash (or the browser) posting again changes nothing.
    assert_billing_redirect(&app.post_form(RETURN, &fields).await, order_id);
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
    assert_eq!(app.count("SELECT count(*) FROM payment_events").await, 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tampered_returns_are_rejected(db: PgPool) {
    let (app, brand, order_id) = live_app_with_order(db, "spark_15").await;
    // Signed for Rs 1, then the amount is edited to the real price.
    let mut fields = signed_return(order_id, 100, &[]);
    fields.iter_mut().find(|(k, _)| k == "pp_Amount").unwrap().1 = "119900".into();
    app.post_form(RETURN, &fields)
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
    // No hash at all.
    let mut unsigned = signed_return(order_id, 119_900, &[]);
    unsigned.pop();
    app.post_form(RETURN, &unsigned)
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
    // Not a form.
    app.call(
        ApiRequest::post(RETURN)
            .origin(None)
            .raw("application/json", "{}"),
    )
    .await
    .assert_problem(StatusCode::BAD_REQUEST, "bad_request");

    assert_eq!(app.order_status(order_id).await, "pending");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);
    assert_eq!(
        app.count(
            "SELECT count(*) FROM payment_events WHERE signature_ok = false AND order_id IS NULL"
        )
        .await,
        2
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_signed_amount_mismatch_is_not_credited(db: PgPool) {
    let (app, brand, order_id) = live_app_with_order(db, "spark_15").await;
    let res = app
        .post_form(RETURN, &signed_return(order_id, 100, &[]))
        .await;
    assert_billing_redirect(&res, order_id);
    assert_eq!(app.order_status(order_id).await, "failed");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn declined_payments_fail_with_the_message(db: PgPool) {
    let (app, brand, order_id) = live_app_with_order(db, "brand_pass").await;
    let res = app
        .post_form(
            RETURN,
            &signed_return(
                order_id,
                129_900,
                &[
                    ("pp_ResponseCode", "157"),
                    (
                        "pp_ResponseMessage",
                        "Transaction is pending. (Please check the transaction status later)",
                    ),
                ],
            ),
        )
        .await;
    assert_billing_redirect(&res, order_id);
    let order = app
        .call(ApiRequest::get(&format!("/api/v1/billing/orders/{order_id}")).cookie(&brand.token))
        .await
        .json();
    assert_eq!(order["status"], "failed");
    let reason = order["failure_reason"].as_str().unwrap();
    assert!(reason.contains("Transaction is pending"), "{reason}");
    assert!(reason.contains("code 157"), "{reason}");
    assert_eq!(
        summary(&app, &brand.token).await["passes"],
        serde_json::json!([])
    );
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);

    // A later successful return for the same order still pays it.
    assert_billing_redirect(
        &app.post_form(RETURN, &signed_return(order_id, 129_900, &[]))
            .await,
        order_id,
    );
    assert_eq!(app.order_status(order_id).await, "paid");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 10);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_return_for_another_reference_is_rejected(db: PgPool) {
    let (app, brand, order_id) = live_app_with_order(db, "spark_5").await;
    // Correctly signed, but the reference belongs to a different order.
    let fields = signed_return(order_id, 49_900, &[("pp_TxnRefNo", "T20261202150000")]);
    app.post_form(RETURN, &fields)
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
    // Correctly signed, for an order that doesn't exist.
    app.post_form(RETURN, &signed_return(Uuid::now_v7(), 49_900, &[]))
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
    assert_eq!(app.order_status(order_id).await, "pending");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_return_is_404_without_jazzcash(db: PgPool) {
    let app = spawn_app(db).await;
    app.post_form(RETURN, &signed_return(Uuid::now_v7(), 49_900, &[]))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
}
