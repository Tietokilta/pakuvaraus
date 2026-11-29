use reqwest::StatusCode;
use sqlx::PgPool;
use tower_sessions::cookie::{Cookie, SameSite};

use crate::common::{ADMIN_PASS, ADMIN_USER, create_admin, create_test_server, login};

mod common;

const SESSION_COOKIE: &str = "id";

fn assert_redirects_to(res: &axum_test::TestResponse, location: &str) {
    res.assert_status_in_range(300..400);
    assert_eq!(res.header("location").to_str().unwrap(), location);
}

#[sqlx::test]
async fn login_page_renders(pool: PgPool) {
    let (server, _) = create_test_server(pool);
    let res = server.get("/login").await;
    res.assert_status_ok();
    assert!(res.content_type().starts_with("text/html"));
    let html = res.text();
    assert!(html.contains("<form"));
    assert!(html.contains("name=\"username\""));
    assert!(html.contains("name=\"password\""));
}

#[sqlx::test]
async fn login_and_logout(pool: PgPool) {
    create_admin(&pool).await;
    let (mut server, _) = create_test_server(pool);
    server.save_cookies();

    let res = login(&server, ADMIN_USER, ADMIN_PASS).await;
    assert_redirects_to(&res, "/admin");

    let res = server.get("/admin").await;
    res.assert_status_ok();
    assert!(res.text().contains(ADMIN_USER));

    assert_redirects_to(&server.get("/logout").await, "/login");

    let res = server.get("/admin").await;
    res.assert_status(StatusCode::TEMPORARY_REDIRECT);
    assert!(
        res.header("location")
            .to_str()
            .unwrap()
            .starts_with("/login")
    );
}

/// The migrations seed `test-user` with a fixed argon2 hash. Logging in with it checks
/// that hashes stored by earlier versions of the hashing library still verify.
#[sqlx::test]
async fn seeded_password_hash_still_verifies(pool: PgPool) {
    let (mut server, _) = create_test_server(pool);
    server.save_cookies();

    assert_redirects_to(&login(&server, "test-user", "pass123").await, "/admin");
    server.get("/admin").await.assert_status_ok();
}

#[sqlx::test]
async fn bad_credentials_are_rejected(pool: PgPool) {
    create_admin(&pool).await;
    let (mut server, _) = create_test_server(pool);
    server.save_cookies();

    for (user, pass) in [
        (ADMIN_USER, "wrong"),
        (ADMIN_USER, ""),
        ("nobody", ADMIN_PASS),
        ("ADMIN", ADMIN_PASS),
    ] {
        let res = login(&server, user, pass).await;
        res.assert_status_unauthorized();
        assert!(res.text().contains("invalid username or password"));
    }

    server
        .get("/admin")
        .await
        .assert_status(StatusCode::TEMPORARY_REDIRECT);
}

#[sqlx::test]
async fn session_cookie_attributes(pool: PgPool) {
    create_admin(&pool).await;
    let (server, _) = create_test_server(pool);

    let res = login(&server, ADMIN_USER, ADMIN_PASS).await;
    let cookie = res.cookie(SESSION_COOKIE);
    assert_eq!(cookie.http_only(), Some(true));
    assert_eq!(cookie.same_site(), Some(SameSite::Lax));
    assert_eq!(cookie.path(), Some("/"));
    // Session cookie: expires when the browser closes
    assert!(cookie.expires().is_none() && cookie.max_age().is_none());
}

#[sqlx::test]
async fn forged_session_cookie_is_rejected(pool: PgPool) {
    let (server, _) = create_test_server(pool);
    server
        .get("/admin")
        .add_cookie(Cookie::new(SESSION_COOKIE, "forged-session-id"))
        .await
        .assert_status(StatusCode::TEMPORARY_REDIRECT);
}

#[sqlx::test]
async fn password_change_ends_other_sessions(pool: PgPool) {
    create_admin(&pool).await;
    let (server, _) = create_test_server(pool);

    let other_session = login(&server, ADMIN_USER, ADMIN_PASS)
        .await
        .cookie(SESSION_COOKIE);
    let this_session = login(&server, ADMIN_USER, ADMIN_PASS)
        .await
        .cookie(SESSION_COOKIE);
    assert_ne!(other_session.value(), this_session.value());

    server
        .get("/admin")
        .add_cookie(other_session.clone())
        .await
        .assert_status_ok();

    server
        .post("/admin/password")
        .add_cookie(this_session)
        .form(&[
            ("old_password", ADMIN_PASS),
            ("password", "changed"),
            ("password_again", "changed"),
        ])
        .await
        .assert_status_in_range(300..400);

    server
        .get("/admin")
        .add_cookie(other_session)
        .await
        .assert_status(StatusCode::TEMPORARY_REDIRECT);
}

#[sqlx::test]
async fn removed_admin_loses_access(pool: PgPool) {
    create_admin(&pool).await;
    let (server, _) = create_test_server(pool.clone());

    let session = login(&server, ADMIN_USER, ADMIN_PASS)
        .await
        .cookie(SESSION_COOKIE);
    server
        .get("/admin")
        .add_cookie(session.clone())
        .await
        .assert_status_ok();

    sqlx::query!("DELETE FROM users WHERE username = $1", ADMIN_USER)
        .execute(&pool)
        .await
        .unwrap();

    server
        .get("/admin")
        .add_cookie(session)
        .await
        .assert_status(StatusCode::TEMPORARY_REDIRECT);
}
