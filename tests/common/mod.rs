// Each test binary uses a different subset of these helpers.
#![allow(dead_code)]

use axum_test::{TestResponse, TestServer};
use pakuvaraus::{
    auth::{
        password::check_plain_password,
        types::{Credentials, NewPassword},
    },
    db::service::DbService,
    domain::Username,
    email::{
        config::EmailConfig,
        service::{EmailSender, EmailService},
    },
    state::{app_state::AppState, config::AppConfig},
    user::get_users_db::get_user_by_name,
};
use serde_json::json;
use sqlx::PgPool;
use std::sync::Arc;

mod email;
pub mod fixtures;
pub use email::*;

pub const ADMIN_USER: &str = "admin";
pub const ADMIN_PASS: &str = "adminPass123";

pub fn new_password(s: &str) -> NewPassword {
    serde_json::from_value(json!({ "password": s, "password_again": s}))
        .expect("new_password to work")
}

pub fn create_test_server(pool: PgPool) -> (TestServer, Arc<TestSender>) {
    let sender = Arc::new(TestSender::new());
    (create_test_server_with_sender(pool, sender.clone()), sender)
}

pub fn create_test_server_with_sender(pool: PgPool, sender: Arc<dyn EmailSender>) -> TestServer {
    let config = AppConfig {
        base_url: String::new(),
        reservation_page_url: None,
    };
    create_test_server_with_config(pool, sender, config)
}

pub fn create_test_server_with_config(
    pool: PgPool,
    sender: Arc<dyn EmailSender>,
    config: AppConfig,
) -> TestServer {
    let email_service = EmailService {
        sender,
        config: EmailConfig {
            enabled: true,
            approver_email: email::APPROVER_EMAIL.parse().unwrap(),
        },
    };
    let state = AppState {
        db: DbService { pool },
        email: email_service,
        config,
    };
    let app = pakuvaraus::app(state);
    TestServer::new(app).unwrap()
}

pub async fn create_authed_test_server(pool: PgPool) -> (TestServer, Arc<TestSender>) {
    create_admin(&pool).await;
    let (mut server, sender) = create_test_server(pool);
    server.save_cookies();

    login(&server, ADMIN_USER, ADMIN_PASS)
        .await
        .assert_status_in_range(300..400);

    (server, sender)
}

pub async fn login(server: &TestServer, username: &str, password: &str) -> TestResponse {
    let creds = Credentials {
        username: Username::try_from(username.to_string()).expect("a valid username"),
        password: password.to_string().into(),
    };
    server.post("/login").form(&creds).await
}

pub async fn create_admin(pool: &PgPool) {
    let password = ADMIN_PASS.to_string().into();
    let hashed_password = pakuvaraus::auth::password::get_password_hash(password)
        .await
        .expect("failed to hash admin password for test");

    sqlx::query!(
        r#"
        INSERT INTO users (username, password)
        VALUES ($1, $2)
        "#,
        ADMIN_USER,
        hashed_password.as_str()
    )
    .execute(pool)
    .await
    .expect("failed to insert admin user into db");
}

pub async fn db_user_password_matches(pool: &PgPool, username: &str, password: String) -> bool {
    let user = get_user_by_name(pool, username)
        .await
        .expect("db fetch of user to work")
        .expect("db user to exist");

    check_plain_password(password.into(), user.password)
        .await
        .is_ok()
}

pub async fn db_user_exists(pool: &PgPool, username: &str) -> bool {
    get_user_by_name(pool, username)
        .await
        .expect("db fetch of user to work")
        .is_some()
}
