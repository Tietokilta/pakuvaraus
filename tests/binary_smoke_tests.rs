//! Starts the compiled `pakuvaraus` binary against a test database and talks to it over
//! real HTTP. Covers what the in-process tests skip: env configuration, startup
//! migrations, the TCP server, and static file serving. The database starts empty, so
//! the binary has to create the schema and seed `test-user` itself.

use std::{
    net::TcpListener,
    process::{Child, Command},
    time::{Duration, Instant},
};

use reqwest::{Client, StatusCode, Url, header, redirect::Policy};
use serde_json::Value;
use sqlx::PgPool;

use crate::common::fixtures::valid_create_reservation_json;

mod common;

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `DATABASE_URL` pointed at the database `sqlx::test` created for this test.
async fn test_database_url(pool: &PgPool) -> String {
    let db: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(pool)
        .await
        .unwrap();
    let mut url = Url::parse(&std::env::var("DATABASE_URL").unwrap()).unwrap();
    url.set_path(&format!("/{db}"));
    url.to_string()
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn start_server(pool: &PgPool) -> (KillOnDrop, String) {
    let port = free_port();
    let child = Command::new(env!("CARGO_BIN_EXE_pakuvaraus"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("DATABASE_URL", test_database_url(pool).await)
        .env("APPROVER_EMAIL", common::APPROVER_EMAIL)
        .env("EMAIL_ENABLED", "0")
        .env("BIND_ADDR", "127.0.0.1")
        .env("PORT", port.to_string())
        .env("RUST_LOG", "warn")
        .spawn()
        .expect("binary to start");
    let mut child = KillOnDrop(child);
    let base = format!("http://127.0.0.1:{port}");

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if reqwest::get(format!("{base}/login")).await.is_ok() {
            break;
        }
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "server exited during startup"
        );
        assert!(Instant::now() < deadline, "server did not start in time");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (child, base)
}

#[sqlx::test(migrations = false)]
async fn binary_serves_app(pool: PgPool) {
    let (_server, base) = start_server(&pool).await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();

    let res = client.get(format!("{base}/login")).send().await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.text().await.unwrap().contains("<form"));

    let res = client
        .get(format!("{base}/static/styles.css"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(
        res.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/css")
    );

    let res = client
        .get(format!("{base}/no-such-page"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    let res = client
        .post(format!("{base}/reservations"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(valid_create_reservation_json().to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = client
        .get(format!("{base}/reservations"))
        .send()
        .await
        .unwrap();
    let list: Vec<Value> = serde_json::from_str(&res.text().await.unwrap()).unwrap();
    assert_eq!(list.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn binary_login_session(pool: PgPool) {
    let (_server, base) = start_server(&pool).await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();

    let res = client
        .post(format!("{base}/login"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("username=test-user&password=pass123")
        .send()
        .await
        .unwrap();
    assert!(res.status().is_redirection());
    assert_eq!(res.headers()[header::LOCATION], "/admin");
    let set_cookie = res.headers()[header::SET_COOKIE].to_str().unwrap();
    let session = set_cookie.split(';').next().unwrap().to_owned();

    let res = client
        .get(format!("{base}/admin"))
        .header(header::COOKIE, &session)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.text().await.unwrap().contains("test-user"));

    let res = client.get(format!("{base}/admin")).send().await.unwrap();
    assert!(res.status().is_redirection());
}
