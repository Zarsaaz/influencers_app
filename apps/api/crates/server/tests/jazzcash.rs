//! `POST /api/v1/payments/jazzcash/return` (SPEC §7) with `PAYMENT_PROVIDER=live` and
//! test merchant credentials: verification, the server-to-server Status Inquiry that
//! must confirm a "paid" before anything is credited (a stub), idempotency, the audit
//! trail and the `payment_reconcile` job.

mod common;

use axum::http::StatusCode;
use common::{
    APP_ORIGIN, ApiRequest, InquiryAnswer, JAZZCASH_MERCHANT_ID, JAZZCASH_SALT, JazzCashStub,
    TestApp, spawn_app, spawn_jazzcash_app,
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

struct Live {
    app: TestApp,
    brand: common::SignedIn,
    order_id: Uuid,
    stub: JazzCashStub,
    server: wiremock::MockServer,
}

async fn live_app_with_order(db: PgPool, product: &str) -> Live {
    let (app, stub, server) = spawn_jazzcash_app(db).await;
    let brand = app.verified_brand("jazz").await;
    let (order_id, _) = app.start_checkout(&brand.token, product).await;
    Live {
        app,
        brand,
        order_id,
        stub,
        server,
    }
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
    let Live {
        app,
        brand,
        order_id,
        stub,
        server,
    } = live_app_with_order(db, "spark_5").await;
    stub.answer(order_id, InquiryAnswer::Paid(49_900));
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

    // JazzCash (or the browser) posting again changes nothing, and is not asked about
    // again: the order is settled.
    assert_billing_redirect(&app.post_form(RETURN, &fields).await, order_id);
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
    assert_eq!(app.count("SELECT count(*) FROM payment_events").await, 2);
    assert_eq!(JazzCashStub::calls(&server).await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tampered_returns_are_rejected(db: PgPool) {
    let Live {
        app,
        brand,
        order_id,
        stub,
        server,
    } = live_app_with_order(db, "spark_15").await;
    stub.answer(order_id, InquiryAnswer::Paid(119_900));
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
    // Unsigned posts keep metadata only: no payload, a short reason (audit L5).
    assert_eq!(
        app.count(
            "SELECT count(*) FROM payment_events WHERE signature_ok = false AND order_id IS NULL \
             AND payload IS NULL AND reason = 'invalid signature'"
        )
        .await,
        2
    );
    assert_eq!(app.count("SELECT count(*) FROM payment_events").await, 2);
    assert_eq!(
        JazzCashStub::calls(&server).await,
        0,
        "nothing unverified is asked about"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_signed_amount_mismatch_is_not_credited(db: PgPool) {
    let Live {
        app,
        brand,
        order_id,
        stub,
        ..
    } = live_app_with_order(db, "spark_15").await;
    // JazzCash confirms what it really charged: Rs 1.
    stub.answer(order_id, InquiryAnswer::Paid(100));
    let res = app
        .post_form(RETURN, &signed_return(order_id, 100, &[]))
        .await;
    assert_billing_redirect(&res, order_id);
    assert_eq!(app.order_status(order_id).await, "failed");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn declined_payments_fail_with_the_message(db: PgPool) {
    let Live {
        app,
        brand,
        order_id,
        stub,
        ..
    } = live_app_with_order(db, "brand_pass").await;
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

    // A later successful return for the same order still pays it, once JazzCash
    // confirms it.
    stub.answer(order_id, InquiryAnswer::Paid(129_900));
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
    let Live {
        app,
        brand,
        order_id,
        ..
    } = live_app_with_order(db, "spark_5").await;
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

// ---------------------------------------------------------------- server-side confirmation

/// Audit M2: a browser-delivered "paid" is credited only when JazzCash confirms it.
#[sqlx::test(migrations = "../../migrations")]
async fn an_unconfirmed_return_is_never_credited(db: PgPool) {
    let Live {
        app,
        brand,
        order_id,
        stub,
        server,
    } = live_app_with_order(db, "spark_5").await;
    let fields = signed_return(order_id, 49_900, &[]);
    // Pending at JazzCash, unknown there, its API down, or an answer we can't trust: the
    // buyer goes to the billing page, the order stays pending, nothing is credited.
    for answer in [
        InquiryAnswer::Payment("157"),
        InquiryAnswer::Unknown,
        InquiryAnswer::ServerError,
        InquiryAnswer::BadHash(49_900),
    ] {
        stub.answer(order_id, answer.clone());
        let res = app.post_form(RETURN, &fields).await;
        assert_billing_redirect(&res, order_id);
        assert_eq!(app.order_status(order_id).await, "pending", "{answer:?}");
        assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);
    }
    assert_eq!(JazzCashStub::calls(&server).await, 4);

    // JazzCash says it was declined, whatever the browser claimed.
    stub.answer(order_id, InquiryAnswer::Payment("199"));
    assert_billing_redirect(&app.post_form(RETURN, &fields).await, order_id);
    let order = app
        .call(ApiRequest::get(&format!("/api/v1/billing/orders/{order_id}")).cookie(&brand.token))
        .await
        .json();
    assert_eq!(order["status"], "failed");
    assert!(
        order["failure_reason"]
            .as_str()
            .unwrap()
            .contains("code 199")
    );
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);

    // Confirmed at last: credited once.
    stub.answer(order_id, InquiryAnswer::Paid(49_900));
    assert_billing_redirect(&app.post_form(RETURN, &fields).await, order_id);
    assert_eq!(app.order_status(order_id).await, "paid");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
}

async fn backdate(app: &TestApp, order_id: Uuid, minutes: i32) {
    sqlx::query("UPDATE orders SET created_at = now() - make_interval(mins => $2) WHERE id = $1")
        .bind(order_id)
        .bind(minutes)
        .execute(&app.db)
        .await
        .expect("backdate order");
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_reconcile_job_settles_or_cancels_pending_orders(db: PgPool) {
    let Live {
        app,
        brand,
        order_id: paid_later,
        stub,
        server,
    } = live_app_with_order(db, "spark_5").await;
    // Paid, but the buyer closed the tab before the return.
    stub.answer(paid_later, InquiryAnswer::Paid(49_900));
    backdate(&app, paid_later, 6).await;
    // Declined at JazzCash.
    let (declined, _) = app.start_checkout(&brand.token, "spark_5").await;
    stub.answer(declined, InquiryAnswer::Payment("199"));
    backdate(&app, declined, 30).await;
    // Abandoned on the hosted page a day ago.
    let (abandoned, _) = app.start_checkout(&brand.token, "spark_5").await;
    backdate(&app, abandoned, 25 * 60).await;
    // A day old, but JazzCash can't be asked right now: retried later, not cancelled.
    let (unreachable, _) = app.start_checkout(&brand.token, "spark_5").await;
    stub.answer(unreachable, InquiryAnswer::ServerError);
    backdate(&app, unreachable, 25 * 60).await;
    // Still pending at JazzCash, an hour old: asked again next time.
    let (waiting, _) = app.start_checkout(&brand.token, "spark_5").await;
    stub.answer(waiting, InquiryAnswer::Payment("157"));
    backdate(&app, waiting, 60).await;
    // Too new to ask about.
    let (fresh, _) = app.start_checkout(&brand.token, "spark_5").await;
    stub.answer(fresh, InquiryAnswer::Paid(49_900));

    // Registered with the jobs framework and the dev trigger.
    let res = app
        .post_json(
            "/api/v1/dev/jobs/payment_reconcile/run",
            &serde_json::json!({}),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let report = res.json();
    assert_eq!(report["job"], "payment_reconcile");
    assert_eq!(report["ran"], true);
    assert_eq!(report["processed"], 5, "{report}");
    assert_eq!(report["succeeded"], 4, "{report}");
    assert_eq!(report["failed"], 1, "{report}");

    assert_eq!(app.order_status(paid_later).await, "paid");
    assert_eq!(app.order_status(declined).await, "failed");
    assert_eq!(app.order_status(abandoned).await, "cancelled");
    assert_eq!(app.order_status(unreachable).await, "pending");
    assert_eq!(app.order_status(waiting).await, "pending");
    assert_eq!(app.order_status(fresh).await, "pending");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
    assert_eq!(
        JazzCashStub::calls(&server).await,
        5,
        "the fresh order was not asked about"
    );

    // Running again credits nothing twice.
    server::jobs::run(&app.state, server::jobs::Job::PaymentReconcile)
        .await
        .unwrap();
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
    // A cancelled order ignores a late "paid".
    stub.answer(abandoned, InquiryAnswer::Paid(49_900));
    assert_billing_redirect(
        &app.post_form(RETURN, &signed_return(abandoned, 49_900, &[]))
            .await,
        abandoned,
    );
    assert_eq!(app.order_status(abandoned).await, "cancelled");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_reconcile_job_uses_the_mock_outcome_in_mock_mode(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("mockrec").await;
    let (never_paid, _) = app.start_checkout(&brand.token, "spark_5").await;
    backdate(&app, never_paid, 10).await;
    let report = server::jobs::run(&app.state, server::jobs::Job::PaymentReconcile)
        .await
        .unwrap();
    assert_eq!((report.processed, report.succeeded), (1, 1));
    assert_eq!(app.order_status(never_paid).await, "pending");
    backdate(&app, never_paid, 25 * 60).await;
    server::jobs::run(&app.state, server::jobs::Job::PaymentReconcile)
        .await
        .unwrap();
    assert_eq!(app.order_status(never_paid).await, "cancelled");

    // The mock page's answer is what the mock "inquiry" returns.
    let (paid, _) = app.start_checkout(&brand.token, "spark_5").await;
    assert_eq!(
        app.mock_complete(paid, "paid", &[]).await.status,
        StatusCode::SEE_OTHER
    );
    assert_eq!(app.order_status(paid).await, "paid");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
}
