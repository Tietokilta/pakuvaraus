use std::sync::Arc;

use pakuvaraus::{
    auth::auth_session::AdminCap,
    db::UpdateOutcome,
    reservation::{
        approve_reservation_db::approve_reservation,
        edit_reservation_db::set_cancel_by_id,
        get_reservations_db::{get_reservation_by_id, get_reservations},
        types::{EditKey, Reservation},
    },
    state::config::{AppConfig, ReservationPageUrl},
};
use reqwest::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::common::{
    APPROVER_EMAIL, FailingSender, SentMail, TestSender, create_test_server,
    create_test_server_with_config, create_test_server_with_sender,
    fixtures::{insert_reservation, reservation_json, set, valid_create_reservation_json},
};

mod common;

async fn db_reservations(pool: &PgPool) -> Vec<Reservation> {
    get_reservations(&AdminCap::for_test(), pool)
        .await
        .expect("fetching reservations to work")
}

/// Extracts the link from a confirmation email. With the test server's empty
/// base URL it is the cancel path (`/reservations/cancel/<key>`).
fn cancel_path(mail: &SentMail) -> String {
    let marker = "<a href=\"";
    let start = mail.html.find(marker).expect("link in email") + marker.len();
    let href = mail.html.get(start..).unwrap().split('"').next().unwrap();
    // The address is also there to read, for mail apps that hide where a link goes
    assert!(
        mail.html.contains(&format!("Link text: {href}")),
        "link text differs from the link {href}"
    );
    href.replace("&#x2f;", "/").replace("&#47;", "/")
}

#[sqlx::test]
async fn valid_reservation_is_stored(pool: PgPool) {
    let (server, _) = create_test_server(pool.clone());
    let mut body = valid_create_reservation_json();
    set(&mut body, "full_name", "  Teemu Teekkari  ");
    set(&mut body, "email", " Teemu.Teekkari@Aalto.FI ");

    let res = server.post("/reservations").json(&body).await;
    res.assert_status_ok();

    let reservations = db_reservations(&pool).await;
    assert_eq!(reservations.len(), 1);
    let r = reservations.first().unwrap();
    // The response describes the new reservation without personal data
    assert_eq!(
        res.json::<Value>(),
        json!({
            "id": r.id,
            "start_time": "2026-10-12T15:00:00Z",
            "end_time": "2026-10-12T18:00:00Z",
            "internal": false,
            "status": "pending"
        })
    );
    assert_eq!(r.full_name.as_str(), "Teemu Teekkari");
    assert_eq!(r.email.as_str(), "teemu.teekkari@aalto.fi");
    assert_eq!(r.start_time.to_rfc3339(), "2026-10-12T15:00:00+00:00");
    assert_eq!(r.end_time.to_rfc3339(), "2026-10-12T18:00:00+00:00");
    assert!(!r.internal);
    assert!(!r.approved);
    assert!(!r.cancelled);
}

#[sqlx::test]
async fn reservation_accepts_offset_timestamps(pool: PgPool) {
    let (server, _) = create_test_server(pool.clone());
    server
        .post("/reservations")
        .json(&reservation_json(
            "2026-10-12T18:00:00+03:00",
            "2026-10-12T21:00:00+03:00",
            false,
        ))
        .await
        .assert_status_ok();

    let r = db_reservations(&pool).await.pop().unwrap();
    assert_eq!(r.start_time.to_rfc3339(), "2026-10-12T15:00:00+00:00");
    assert_eq!(r.end_time.to_rfc3339(), "2026-10-12T18:00:00+00:00");
}

#[sqlx::test]
async fn reservation_sends_contract_and_confirmation_emails(pool: PgPool) {
    let (server, sender) = create_test_server(pool);

    server
        .post("/reservations")
        .json(&valid_create_reservation_json())
        .await
        .assert_status_ok();

    let mails = sender.take();
    assert_eq!(mails.len(), 2);

    let contract = mails
        .iter()
        .find(|m| m.to == APPROVER_EMAIL)
        .expect("contract email to approver");
    assert!(contract.subject.contains("Temeu Teekkari"));
    assert!(contract.html.contains("teemu.teekkari@aalto.fi"));
    assert!(contract.html.contains("+358 9 31580001"));
    assert_eq!(contract.attachments.len(), 1);
    let pdf = contract.attachments.first().unwrap();
    assert_eq!(pdf.content_type, "application/pdf");
    assert!(pdf.filename.contains("Temeu Teekkari"));
    assert!(pdf.data.starts_with(b"%PDF-"), "attachment is not a PDF");
    assert!(pdf.data.len() > 1000, "PDF is suspiciously small");

    let confirmation = mails
        .iter()
        .find(|m| m.to == "teemu.teekkari@aalto.fi")
        .expect("confirmation email to reserver");
    assert!(confirmation.attachments.is_empty());
    assert!(confirmation.html.contains("Temeu Teekkari"));
    assert!(cancel_path(confirmation).starts_with("/reservations/cancel/"));
}

#[sqlx::test]
async fn reservation_is_kept_when_email_fails(pool: PgPool) {
    let server = create_test_server_with_sender(pool.clone(), Arc::new(FailingSender));

    server
        .post("/reservations")
        .json(&valid_create_reservation_json())
        .await
        .assert_status_ok();

    assert_eq!(db_reservations(&pool).await.len(), 1);
}

#[sqlx::test]
async fn invalid_reservations_are_rejected(pool: PgPool) {
    let (server, sender) = create_test_server(pool.clone());

    let cases: &[(&str, Value)] = &[
        ("phone_number", json!("123")),
        ("phone_number", json!("abc")),
        ("email", json!("not-an-email")),
        ("email", json!("missing@")),
        ("full_name", json!("   ")),
        ("full_name", json!("x".repeat(513))),
        ("address", json!("")),
        ("address", json!("x".repeat(129))),
        ("start_time", json!("2026-10-12T18:00:00Z")),
        ("start_time", json!("2026-10-12T19:00:00Z")),
        ("start_time", json!("tomorrow")),
        ("internal", json!("yes")),
    ];

    for (field, value) in cases {
        let mut body = valid_create_reservation_json();
        set(&mut body, *field, value.clone());
        let res = server.post("/reservations").json(&body).await;
        assert!(
            res.status_code().is_client_error(),
            "{field} = {value} got status {}",
            res.status_code()
        );
    }

    for field in ["full_name", "start_time", "used_outside_finland"] {
        let mut body = valid_create_reservation_json();
        body.as_object_mut().unwrap().remove(field);
        let res = server.post("/reservations").json(&body).await;
        assert!(
            res.status_code().is_client_error(),
            "missing {field} got status {}",
            res.status_code()
        );
    }

    server
        .post("/reservations")
        .text("{not json")
        .content_type("application/json")
        .await
        .assert_status_failure();

    assert!(db_reservations(&pool).await.is_empty());
    assert!(sender.take().is_empty());
}

#[sqlx::test]
async fn text_fields_at_max_length_are_accepted(pool: PgPool) {
    let (server, _) = create_test_server(pool);
    let mut body = valid_create_reservation_json();
    set(&mut body, "full_name", "ä".repeat(512));
    set(&mut body, "address", "ö".repeat(128));

    server
        .post("/reservations")
        .json(&body)
        .await
        .assert_status_ok();
}

/// Overlap rules enforced by the database constraints in `migrations/`:
/// internal and external reservations may not overlap their own kind, an external
/// reservation may not overlap an internal one, and cancelled reservations never block.
#[sqlx::test]
async fn overlap_rules(pool: PgPool) {
    struct Case {
        name: &'static str,
        existing: (&'static str, &'static str, bool),
        new: (&'static str, &'static str, bool),
        accepted: bool,
    }
    let cases = [
        Case {
            name: "internal over internal",
            existing: ("2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", true),
            new: ("2026-10-12T11:00:00Z", "2026-10-12T13:00:00Z", true),
            accepted: false,
        },
        Case {
            name: "external over external",
            existing: ("2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false),
            new: ("2026-10-12T09:00:00Z", "2026-10-12T10:30:00Z", false),
            accepted: false,
        },
        Case {
            name: "external over internal",
            existing: ("2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", true),
            new: ("2026-10-12T10:30:00Z", "2026-10-12T11:00:00Z", false),
            accepted: false,
        },
        Case {
            name: "internal over external",
            existing: ("2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false),
            new: ("2026-10-12T09:00:00Z", "2026-10-12T13:00:00Z", true),
            accepted: true,
        },
        Case {
            name: "back to back",
            existing: ("2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", true),
            new: ("2026-10-12T12:00:00Z", "2026-10-12T14:00:00Z", true),
            accepted: true,
        },
        Case {
            name: "external back to back with internal",
            existing: ("2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", true),
            new: ("2026-10-12T08:00:00Z", "2026-10-12T10:00:00Z", false),
            accepted: true,
        },
    ];

    let (server, _) = create_test_server(pool.clone());
    for case in cases {
        sqlx::query!("DELETE FROM reservations")
            .execute(&pool)
            .await
            .unwrap();
        let (start, end, internal) = case.existing;
        insert_reservation(&pool, start, end, internal).await;

        let (start, end, internal) = case.new;
        let res = server
            .post("/reservations")
            .json(&reservation_json(start, end, internal))
            .await;

        if case.accepted {
            res.assert_status_ok();
            assert_eq!(db_reservations(&pool).await.len(), 2, "{}", case.name);
        } else {
            res.assert_status_conflict();
            assert_eq!(
                res.json::<Value>(),
                json!({ "error": "there is an overlapping reservation" }),
                "{}",
                case.name
            );
            assert_eq!(db_reservations(&pool).await.len(), 1, "{}", case.name);
        }
    }
}

#[sqlx::test]
async fn rejected_overlap_sends_no_email(pool: PgPool) {
    let (server, sender) = create_test_server(pool.clone());
    insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", true).await;

    server
        .post("/reservations")
        .json(&reservation_json(
            "2026-10-12T11:00:00Z",
            "2026-10-12T13:00:00Z",
            false,
        ))
        .await
        .assert_status_conflict();

    assert!(sender.take().is_empty());
}

#[sqlx::test]
async fn cancel_link_cancels_and_frees_the_slot(pool: PgPool) {
    let (server, sender) = create_test_server(pool.clone());
    let body = valid_create_reservation_json();

    server
        .post("/reservations")
        .json(&body)
        .await
        .assert_status_ok();
    let mails = sender.take();
    let confirmation = mails
        .iter()
        .find(|m| m.to != APPROVER_EMAIL)
        .expect("confirmation email");
    let path = cancel_path(confirmation);

    server
        .post("/reservations")
        .json(&body)
        .await
        .assert_status_conflict();

    server.post(&path).await.assert_status_ok();
    let reservations = db_reservations(&pool).await;
    assert_eq!(reservations.len(), 1);
    assert!(reservations.first().unwrap().cancelled);

    // Cancelling is idempotent
    server.post(&path).await.assert_status_ok();

    server
        .post("/reservations")
        .json(&body)
        .await
        .assert_status_ok();
}

/// The website's reservation page: look the reservation up with the emailed
/// key, see its status change, and cancel it.
#[sqlx::test]
async fn emailed_key_shows_and_cancels_the_reservation(pool: PgPool) {
    let sender = Arc::new(TestSender::new());
    let server = create_test_server_with_config(
        pool.clone(),
        sender.clone(),
        AppConfig {
            base_url: String::new(),
            reservation_page_url: Some("https://example.com/van/reservation/".parse().unwrap()),
        },
    );

    server
        .post("/reservations")
        .json(&valid_create_reservation_json())
        .await
        .assert_status_ok();
    let id = db_reservations(&pool).await.first().unwrap().id;

    // The email links to the website's page, without a double slash before the key
    let mails = sender.take();
    let confirmation = mails
        .iter()
        .find(|m| m.to != APPROVER_EMAIL)
        .expect("confirmation email");
    let link = cancel_path(confirmation);
    let key = link
        .strip_prefix("https://example.com/van/reservation/")
        .expect("link to the website's reservation page");
    assert_eq!(key.len(), 43, "key is 32 bytes of unpadded base64: {key}");

    let reservation = |status: &str| {
        json!({
            "id": id,
            "start_time": "2026-10-12T15:00:00Z",
            "end_time": "2026-10-12T18:00:00Z",
            "internal": false,
            "status": status
        })
    };
    let lookup = format!("/reservations/{key}");
    let cancel = format!("/reservations/{key}/cancel");

    let res = server.get(&lookup).await;
    res.assert_status_ok();
    assert_eq!(res.json::<Value>(), reservation("pending"));
    assert_eq!(res.header("cache-control"), "private, no-store");

    assert_eq!(
        approve_reservation(&AdminCap::for_test(), &pool, true, id)
            .await
            .unwrap(),
        UpdateOutcome::Updated
    );
    assert_eq!(
        server.get(&lookup).await.json::<Value>(),
        reservation("approved")
    );

    let res = server.post(&cancel).await;
    res.assert_status_ok();
    assert_eq!(res.json::<Value>(), reservation("cancelled"));

    // Cancelling again changes nothing, and the lookup shows the cancellation
    assert_eq!(
        server.post(&cancel).await.json::<Value>(),
        reservation("cancelled")
    );
    assert_eq!(
        server.get(&lookup).await.json::<Value>(),
        reservation("cancelled")
    );
}

#[test]
fn reservation_page_url_must_take_a_key_in_its_path() {
    for url in [
        "https://example.com/van?lang=fi",
        "https://example.com/van#details",
        "mailto:van@example.com",
        "https://user:secret@example.com/van",
        "/van",
        "example.com/van",
        // Parses as a URL whose scheme is `localhost`
        "localhost:3001/fi/pakuvaraus",
    ] {
        assert!(url.parse::<ReservationPageUrl>().is_err(), "accepted {url}");
    }

    // Whatever slashes it ends in, the key is the next part of the path
    let key = EditKey::new();
    for (url, page) in [
        ("https://example.com", "https://example.com"),
        (
            "http://localhost:3001/fi/pakuvaraus",
            "http://localhost:3001/fi/pakuvaraus",
        ),
        (
            "http://localhost:3001/fi/pakuvaraus/",
            "http://localhost:3001/fi/pakuvaraus",
        ),
        (
            "http://localhost:3001/fi/pakuvaraus//",
            "http://localhost:3001/fi/pakuvaraus",
        ),
    ] {
        let config = AppConfig {
            base_url: String::new(),
            reservation_page_url: Some(url.parse().expect(url)),
        };
        assert_eq!(
            config.reservation_link(&key),
            format!("{page}/{}", key.as_str())
        );
    }
}

#[sqlx::test]
async fn cancel_rejects_bad_keys(pool: PgPool) {
    let (server, _) = create_test_server(pool.clone());
    let r = insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", false).await;

    let unknown_but_well_formed = "A".repeat(43);
    // %FF is not UTF-8, so it is not even text
    for key in ["nope", "%00", "%FF", unknown_but_well_formed.as_str()] {
        let res = server.post(&format!("/reservations/cancel/{key}")).await;
        assert!(
            res.status_code().is_client_error(),
            "key {key:?} got status {}",
            res.status_code()
        );
        // The API tells nothing about a wrong key but that it is not a reservation's
        for res in [
            server.post(&format!("/reservations/{key}/cancel")).await,
            server.get(&format!("/reservations/{key}")).await,
        ] {
            assert_eq!(res.status_code(), StatusCode::NOT_FOUND, "key {key:?}");
            assert_eq!(
                res.json::<Value>(),
                json!({ "error": "the requested resource was not found" }),
                "key {key:?}"
            );
        }
    }
    // A reservation's number is not its key
    server
        .get(&format!("/reservations/{}", r.id))
        .await
        .assert_status_not_found();

    let r = get_reservation_by_id(&AdminCap::for_test(), &pool, r.id)
        .await
        .unwrap()
        .unwrap();
    assert!(!r.cancelled);
}

#[sqlx::test]
async fn list_reservations_exposes_only_times(pool: PgPool) {
    let (server, _) = create_test_server(pool.clone());
    insert_reservation(&pool, "2026-10-13T10:00:00Z", "2026-10-13T12:00:00Z", false).await;
    insert_reservation(&pool, "2026-10-12T10:00:00Z", "2026-10-12T12:00:00Z", true).await;

    let res = server.get("/reservations").await;
    res.assert_status_ok();
    assert!(res.content_type().starts_with("application/json"));

    // Ordered by start time
    assert_eq!(
        res.json::<Value>(),
        json!([
            { "start_time": "2026-10-12T10:00:00Z", "end_time": "2026-10-12T12:00:00Z", "internal": true, "approved": false },
            { "start_time": "2026-10-13T10:00:00Z", "end_time": "2026-10-13T12:00:00Z", "internal": false, "approved": false },
        ])
    );
}

#[sqlx::test]
async fn list_reservations_filters_range_and_cancelled(pool: PgPool) {
    let (server, _) = create_test_server(pool.clone());
    let cap = AdminCap::for_test();

    let inside =
        insert_reservation(&pool, "2026-10-12T15:00:00Z", "2026-10-12T18:00:00Z", true).await;
    approve_reservation(&cap, &pool, true, inside.id)
        .await
        .unwrap()
        .ok_or(())
        .unwrap();
    // Starts before `from` but ends inside the range
    insert_reservation(&pool, "2026-10-11T20:00:00Z", "2026-10-12T01:00:00Z", false).await;
    let cancelled =
        insert_reservation(&pool, "2026-10-13T08:00:00Z", "2026-10-13T09:00:00Z", false).await;
    assert!(
        set_cancel_by_id(&cap, &pool, cancelled.id, true)
            .await
            .unwrap()
    );
    // Ends exactly at `from`, so it does not overlap
    insert_reservation(&pool, "2026-10-11T10:00:00Z", "2026-10-12T00:00:00Z", true).await;
    // Starts exactly at `to`, so it does not overlap either
    insert_reservation(&pool, "2026-10-19T00:00:00Z", "2026-10-19T09:00:00Z", false).await;

    let res = server
        .get("/reservations?from=2026-10-12T00:00:00Z&to=2026-10-19T00:00:00Z")
        .await;
    res.assert_status_ok();
    res.assert_json(&json!([
        { "start_time": "2026-10-11T20:00:00Z", "end_time": "2026-10-12T01:00:00Z", "internal": false, "approved": false },
        { "start_time": "2026-10-12T15:00:00Z", "end_time": "2026-10-12T18:00:00Z", "internal": true, "approved": true },
    ]));

    // Without a range, everything except the cancelled reservation
    let all: Vec<Value> = server.get("/reservations").await.json();
    assert_eq!(all.len(), 4);

    // An empty or reversed range overlaps nothing, even a reservation around it
    for range in [
        "from=2026-10-12T16:00:00Z&to=2026-10-12T16:00:00Z",
        "from=2026-10-12T17:00:00Z&to=2026-10-12T16:00:00Z",
    ] {
        server
            .get(&format!("/reservations?{range}"))
            .await
            .assert_json(&json!([]));
    }

    server
        .get("/reservations?from=yesterday")
        .await
        .assert_status_bad_request();
}

#[sqlx::test]
async fn list_reservations_empty(pool: PgPool) {
    let (server, _) = create_test_server(pool);
    let res = server.get("/reservations").await;
    res.assert_status_ok();
    assert_eq!(res.json::<Value>(), json!([]));
}
