//! Redis resilience: when the server drops the API's Redis connection (as when Docker
//! Desktop's port forwarding stalled for a few minutes), the API reconnects by itself.
//! Session-protected requests may fail closed (503) once, then succeed again without a
//! restart.
//!
//! The test kills only this app's connection (`CLIENT KILL ID`), so other tests and a
//! running dev API that share the Redis server are not disturbed.

mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{TestApp, redis_url, spawn_app};
use sqlx::PgPool;

/// The id Redis gives the app's (shared, multiplexed) connection.
async fn app_connection_id(app: &TestApp) -> i64 {
    let mut conn = app.state.redis.clone();
    redis::cmd("CLIENT")
        .arg("ID")
        .query_async(&mut conn)
        .await
        .expect("CLIENT ID")
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_api_recovers_after_redis_drops_its_connection(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("recover").await;
    assert_eq!(app.me(&brand.token).await.status, StatusCode::OK);
    let before = app_connection_id(&app).await;

    // From a separate connection, the server closes the app's connection.
    let client = redis::Client::open(redis_url()).expect("redis url");
    let mut admin = client
        .get_multiplexed_async_connection()
        .await
        .expect("separate connection");
    let killed: i64 = redis::cmd("CLIENT")
        .arg("KILL")
        .arg("ID")
        .arg(before)
        .query_async(&mut admin)
        .await
        .expect("CLIENT KILL");
    assert_eq!(killed, 1);

    // A session-protected request works again within a couple of tries.
    let mut statuses = Vec::new();
    for _ in 0..5 {
        let status = app.me(&brand.token).await.status;
        statuses.push(status);
        if status == StatusCode::OK {
            break;
        }
        // Fails closed meanwhile, never anything else.
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{statuses:?}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    assert_eq!(statuses.last(), Some(&StatusCode::OK), "{statuses:?}");
    assert!(statuses.len() <= 3, "recovered only after {statuses:?}");
    // On a new connection, and everything else that uses Redis works too.
    assert_ne!(app_connection_id(&app).await, before);
    let other = app.signup("after").await;
    assert_eq!(app.me(&other.token).await.status, StatusCode::OK);
}
