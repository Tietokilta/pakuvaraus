use pakuvaraus::{
    auth::auth_session::AdminCap,
    reservation::{
        approve_reservation_db::approve_reservation, edit_reservation_db::set_cancel_by_id,
        get_reservations_db::get_reservation_by_id, types::Reservation,
    },
};
use reqwest::{Method, StatusCode};
use sqlx::PgPool;

use crate::common::{ADMIN_USER, create_authed_test_server, fixtures::insert_reservation};

mod common;

async fn fetch(pool: &PgPool, id: i32) -> Reservation {
    get_reservation_by_id(&AdminCap::for_test(), pool, id)
        .await
        .expect("fetching reservation to work")
        .expect("reservation to exist")
}

async fn cancel(pool: &PgPool, id: i32) {
    assert!(
        set_cancel_by_id(&AdminCap::for_test(), pool, id, true)
            .await
            .unwrap()
    );
}

/// The part of the admin page from the `<h2>` heading to the next `<h2>`.
fn section<'a>(html: &'a str, heading: &str) -> &'a str {
    let start = html
        .find(&format!("<h2>{heading}</h2>"))
        .expect("section heading in page");
    let rest = html.get(start + 4..).unwrap();
    let end = rest.find("<h2>").unwrap_or(rest.len());
    rest.get(..end).unwrap()
}

/// The table row for reservation `id` in `html`.
fn row(html: &str, id: i32) -> &str {
    let marker = format!("<td>{id}</td>");
    let start = html.find(&marker).expect("row for reservation");
    let rest = html.get(start..).unwrap();
    rest.get(..rest.find("</tr>").unwrap()).unwrap()
}

#[sqlx::test]
async fn admin_page_sorts_reservations_into_sections(pool: PgPool) {
    let (server, _) = create_authed_test_server(pool.clone()).await;
    let pending =
        insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:30:00Z", false).await;
    let approved =
        insert_reservation(&pool, "2026-10-13T10:00:00Z", "2026-10-13T12:00:00Z", true).await;
    let cancelled =
        insert_reservation(&pool, "2026-10-14T10:00:00Z", "2026-10-14T12:00:00Z", false).await;
    approve_reservation(&AdminCap::for_test(), &pool, true, approved.id)
        .await
        .unwrap()
        .ok_or(())
        .unwrap();
    cancel(&pool, cancelled.id).await;

    let res = server.get("/admin").await;
    res.assert_status_ok();
    let html = res.text();

    let pending_html = section(&html, "Pending reservations");
    let pending_row = row(pending_html, pending.id);
    assert!(pending_row.contains("2026-10-12 13:00 +03:00"));
    assert!(pending_row.contains("2026-10-12 15:30 +03:00"));
    assert!(pending_row.contains("2h 30m"));
    assert!(pending_row.contains("teemu.teekkari@aalto.fi"));
    assert!(pending_row.contains(&format!("/admin/reservations/{}/approve", pending.id)));
    assert!(!pending_html.contains(&format!("<td>{}</td>", approved.id)));
    assert!(!pending_html.contains(&format!("<td>{}</td>", cancelled.id)));

    let approved_html = section(&html, "Approved reservations");
    let approved_row = row(approved_html, approved.id);
    assert!(approved_row.contains(&format!("/admin/reservations/{}/cancel", approved.id)));
    assert!(!approved_row.contains("/approve"));
    assert!(!approved_html.contains(&format!("<td>{}</td>", pending.id)));

    let cancelled_html = section(&html, "Cancelled reservations");
    let cancelled_row = row(cancelled_html, cancelled.id);
    assert!(cancelled_row.contains(&format!("/admin/reservations/{}/restore", cancelled.id)));
    assert!(cancelled_row.contains(&format!("/admin/reservations/{}/remove", cancelled.id)));
    assert!(!cancelled_html.contains(&format!("<td>{}</td>", pending.id)));
}

#[sqlx::test]
async fn admin_page_lists_admins(pool: PgPool) {
    let (server, _) = create_authed_test_server(pool).await;
    let html = server.get("/admin").await.text();
    let admins = section(&html, "Administrators");
    assert!(admins.contains(&format!("<strong>{ADMIN_USER}</strong>")));
    assert!(admins.contains("<strong>test-user</strong>"));
}

#[sqlx::test]
async fn admin_page_shows_overlaps(pool: PgPool) {
    let (server, _) = create_authed_test_server(pool.clone()).await;
    let external =
        insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false).await;
    let internal =
        insert_reservation(&pool, "2026-10-12T11:00:00Z", "2026-10-12T13:00:00Z", true).await;
    let separate =
        insert_reservation(&pool, "2026-10-12T13:00:00Z", "2026-10-12T14:00:00Z", false).await;

    let html = server.get("/admin").await.text();
    let pending = section(&html, "Pending reservations");
    assert!(row(pending, external.id).contains(&format!("{} - (1h 0m)", internal.id)));
    assert!(row(pending, internal.id).contains(&format!("{} - (1h 0m)", external.id)));
    assert!(!row(pending, separate.id).contains(" - ("));
}

#[sqlx::test]
async fn cancelled_reservation_shows_what_it_would_overlap(pool: PgPool) {
    let (server, _) = create_authed_test_server(pool.clone()).await;
    let cancelled =
        insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false).await;
    cancel(&pool, cancelled.id).await;
    let active =
        insert_reservation(&pool, "2026-10-12T10:30:00Z", "2026-10-12T11:00:00Z", false).await;

    let html = server.get("/admin").await.text();
    let cancelled_row = row(section(&html, "Cancelled reservations"), cancelled.id);
    assert!(cancelled_row.contains(&format!("{} - (0h 30m)", active.id)));
    let active_row = row(section(&html, "Pending reservations"), active.id);
    assert!(!active_row.contains(" - ("));
}

#[sqlx::test]
async fn approve_reservation_works(pool: PgPool) {
    let (server, _) = create_authed_test_server(pool.clone()).await;
    let r = insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false).await;

    let res = server
        .post(&format!("/admin/reservations/{}/approve", r.id))
        .await;
    res.assert_status_in_range(300..400);
    assert_eq!(res.header("location").to_str().unwrap(), "/admin");
    assert!(fetch(&pool, r.id).await.approved);

    server
        .post("/admin/reservations/4919/approve")
        .await
        .assert_status_not_found();
}

#[sqlx::test]
async fn cancel_and_restore_reservation(pool: PgPool) {
    let (server, _) = create_authed_test_server(pool.clone()).await;
    let r = insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false).await;

    server
        .post(&format!("/admin/reservations/{}/cancel", r.id))
        .await
        .assert_status_in_range(300..400);
    assert!(fetch(&pool, r.id).await.cancelled);

    server
        .post(&format!("/admin/reservations/{}/restore", r.id))
        .await
        .assert_status_in_range(300..400);
    assert!(!fetch(&pool, r.id).await.cancelled);

    for action in ["cancel", "restore"] {
        server
            .post(&format!("/admin/reservations/4919/{action}"))
            .await
            .assert_status_not_found();
    }
}

#[sqlx::test]
async fn restore_is_blocked_by_overlapping_reservation(pool: PgPool) {
    let (server, _) = create_authed_test_server(pool.clone()).await;
    let cancelled =
        insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false).await;
    cancel(&pool, cancelled.id).await;
    insert_reservation(&pool, "2026-10-12T11:00:00Z", "2026-10-12T13:00:00Z", true).await;

    server
        .post(&format!("/admin/reservations/{}/restore", cancelled.id))
        .await
        .assert_status_failure();
    assert!(fetch(&pool, cancelled.id).await.cancelled);
}

#[sqlx::test]
async fn admin_forms_render(pool: PgPool) {
    let (server, _) = create_authed_test_server(pool).await;

    let html = server.get("/admin/new").await.text();
    assert!(html.contains("action=\"/admin/new\""));
    assert!(html.contains("name=\"password_again\""));

    let html = server.get("/admin/password").await.text();
    assert!(html.contains("action=\"/admin/password\""));
    assert!(html.contains("name=\"old_password\""));
}

#[sqlx::test]
async fn unauthenticated_mutations_change_nothing(pool: PgPool) {
    let (server, _) = common::create_test_server(pool.clone());
    let r = insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false).await;
    let id = r.id;

    let requests = [
        format!("/admin/reservations/{id}/approve"),
        format!("/admin/reservations/{id}/cancel"),
        format!("/admin/reservations/{id}/remove"),
        "/admin/1/remove".to_string(),
    ];
    for path in requests {
        let res = server.method(Method::POST, &path).await;
        res.assert_status(StatusCode::TEMPORARY_REDIRECT);
        assert!(
            res.header("location")
                .to_str()
                .unwrap()
                .starts_with("/login")
        );
    }

    server
        .post("/admin/new")
        .form(&[
            ("username", "intruder"),
            ("password", "x"),
            ("password_again", "x"),
        ])
        .await
        .assert_status(StatusCode::TEMPORARY_REDIRECT);

    let r = fetch(&pool, id).await;
    assert!(!r.approved && !r.cancelled);
    assert!(!common::db_user_exists(&pool, "intruder").await);
    assert!(common::db_user_exists(&pool, "test-user").await);
}
