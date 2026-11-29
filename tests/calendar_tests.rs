//! The public feeds must never carry who made a reservation, and the admin
//! feed must only open with an admin's current token.

use axum_test::TestServer;
use pakuvaraus::reservation::{add_reservation_db::add_reservation, types::EditKey};
use serde_json::Value;
use sqlx::PgPool;

use pakuvaraus::{
    auth::password::get_password_hash,
    user::{
        calendar_token_db::set_calendar_token, get_users_db::get_user_by_name,
        set_password_db::set_password,
    },
};

use crate::common::{
    ADMIN_PASS, ADMIN_USER, create_admin, create_authed_test_server, create_test_server,
    fixtures::reservation_json,
};

mod common;

const NAME: &str = "Leena Leakcheck";
const EMAIL: &str = "leena.leakcheck@example.org";
const ADDRESS: &str = "Salainen polku 13";
const PHONE: &str = "+358401234567";
const PERSONAL: [&str; 6] = [NAME, "Leakcheck", EMAIL, "leena.leakcheck", ADDRESS, PHONE];

/// Inserts a reservation made by the person in `PERSONAL` and returns its id.
async fn insert(pool: &PgPool, start: &str, end: &str, internal: bool) -> i32 {
    let mut body = reservation_json(start, end, internal);
    let obj = body.as_object_mut().unwrap();
    obj.insert("full_name".into(), NAME.into());
    obj.insert("email".into(), EMAIL.into());
    obj.insert("address".into(), ADDRESS.into());
    obj.insert("phone_number".into(), PHONE.into());
    add_reservation(
        pool,
        &serde_json::from_value(body).unwrap(),
        EditKey::new().hash(),
    )
    .await
    .expect("adding reservation to db to work")
    .id
}

/// A pending, an approved, a guild and a cancelled reservation, all by the
/// same person, so every kind of event is in the feeds. Returns the server
/// logged in as an admin.
async fn seed(pool: &PgPool) -> TestServer {
    let (admin, _) = create_authed_test_server(pool.clone()).await;
    insert(pool, "2026-10-12T15:00:00Z", "2026-10-12T18:00:00Z", false).await;
    let approved = insert(pool, "2026-10-13T15:00:00Z", "2026-10-13T18:00:00Z", false).await;
    insert(pool, "2026-10-14T15:00:00Z", "2026-10-14T18:00:00Z", true).await;
    let cancelled = insert(pool, "2026-10-15T15:00:00Z", "2026-10-15T18:00:00Z", false).await;
    admin
        .post(&format!("/admin/reservations/{approved}/approve"))
        .await
        .assert_status_in_range(300..400);
    admin
        .post(&format!("/admin/reservations/{cancelled}/cancel"))
        .await
        .assert_status_in_range(300..400);
    admin
}

/// Checks the unfolded body, so a value split across folded lines is found too.
fn assert_no_personal_data(body: &str) {
    let lower = unfold(body).to_lowercase();
    for value in PERSONAL {
        assert!(
            !lower.contains(&value.to_lowercase()),
            "{value:?} leaked in:\n{body}"
        );
    }
}

fn unfold(body: &str) -> String {
    body.replace("\r\n ", "").replace("\r\n\t", "")
}

/// The content lines of an iCalendar body, unfolded, as (name with any
/// parameters, value).
fn ics_lines(body: &str) -> Vec<(String, String)> {
    unfold(body)
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .map(|l| {
            let (head, value) = l.split_once(':').expect("a content line");
            (head.to_owned(), value.to_owned())
        })
        .collect()
}

/// Creates a calendar link for the logged-in admin and returns the feed path.
async fn create_link(admin: &TestServer) -> String {
    let res = admin.post("/admin/calendar-link").await;
    res.assert_status_ok();
    assert_eq!(res.header("cache-control"), "private, no-store");
    let html = res.text().replace("&#x2f;", "/").replace("&#47;", "/");
    let start = html
        .find("/calendar/admin/")
        .expect("feed link on the page");
    html.get(start..)
        .unwrap()
        .split(['"', '<'])
        .next()
        .unwrap()
        .to_owned()
}

#[sqlx::test]
async fn reservation_list_has_only_slot_fields(pool: PgPool) {
    seed(&pool).await;
    let (server, _) = create_test_server(pool);

    let res = server.get("/reservations").await;
    res.assert_status_ok();
    assert_no_personal_data(&res.text());

    // An allowlist, so a field added later fails here until it is judged safe
    let items: Vec<Value> = res.json();
    assert_eq!(items.len(), 3, "cancelled reservation left out");
    for item in &items {
        let mut keys: Vec<&str> = item
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["approved", "end_time", "internal", "start_time"]);
    }
}

#[sqlx::test]
async fn public_feed_has_only_slot_fields(pool: PgPool) {
    seed(&pool).await;
    let (server, _) = create_test_server(pool);

    // Unknown languages are refused rather than silently shown in English
    let res = server.get("/calendar.ics?lang=xx").await;
    res.assert_status_bad_request();
    assert_no_personal_data(&res.text());

    for (path, summaries) in [
        ("/calendar.ics", ["Van reserved", "Van reserved (pending)"]),
        (
            "/calendar.ics?lang=en",
            ["Van reserved", "Van reserved (pending)"],
        ),
        (
            "/calendar.ics?lang=fi",
            ["Paku varattu", "Paku varattu (odottaa hyväksyntää)"],
        ),
    ] {
        check_public_feed(&server, path, summaries).await;
    }
}

async fn check_public_feed(server: &TestServer, path: &str, summaries: [&str; 2]) {
    let res = server.get(path).await;
    res.assert_status_ok();
    assert!(res.content_type().starts_with("text/calendar"));
    let body = res.text();
    assert_no_personal_data(&body);

    // An allowlist of properties and summaries, so new content fails here
    let lines = ics_lines(&body);
    for (name, value) in &lines {
        let allowed = match name.as_str() {
            "BEGIN" | "END" => ["VCALENDAR", "VEVENT"].contains(&value.as_str()),
            "SUMMARY" => summaries.contains(&value.as_str()),
            "STATUS" => ["TENTATIVE", "CONFIRMED"].contains(&value.as_str()),
            "NAME" | "X-WR-CALNAME" => value == "Pakuvaraus",
            "UID" => value
                .strip_prefix("reservation-")
                .and_then(|v| v.strip_suffix("@pakuvaraus"))
                .is_some_and(|id| id.parse::<i32>().is_ok()),
            "REFRESH-INTERVAL;VALUE=DURATION"
            | "VERSION"
            | "PRODID"
            | "CALSCALE"
            | "X-PUBLISHED-TTL"
            | "DTSTAMP"
            | "DTSTART"
            | "DTEND" => true,
            _ => false,
        };
        assert!(allowed, "unexpected line {name}:{value} in:\n{body}");
    }
    let found: Vec<&str> = lines
        .iter()
        .filter(|(n, _)| n == "SUMMARY")
        .map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(
        found,
        [summaries[1], summaries[0], summaries[1]],
        "pending, approved, pending"
    );

    let starts: Vec<&str> = lines
        .iter()
        .filter(|(n, _)| n == "DTSTART")
        .map(|(_, v)| v.as_str())
        .collect();
    assert_eq!(
        starts,
        ["20261012T150000Z", "20261013T150000Z", "20261014T150000Z"],
        "cancelled reservation left out"
    );
}

#[sqlx::test]
async fn admin_feed_needs_a_current_token(pool: PgPool) {
    let admin = seed(&pool).await;
    let (anon, _) = create_test_server(pool.clone());

    // Without a token, nothing but 404s
    let unknown = format!("/calendar/admin/{}.ics", EditKey::new().as_str());
    for path in [
        "/calendar/admin",
        "/calendar/admin/",
        "/calendar/admin/.ics",
        "/calendar/admin/not-a-token.ics",
        unknown.as_str(),
    ] {
        let res = anon.get(path).await;
        res.assert_status_not_found();
        assert_no_personal_data(&res.text());
    }

    // Creating a link needs a login
    let res = anon.post("/admin/calendar-link").await;
    res.assert_status_in_range(300..400);
    assert!(!res.text().contains("/calendar/admin/"));

    let first = create_link(&admin).await;
    let res = anon.get(&first).await;
    res.assert_status_ok();
    assert_eq!(res.header("cache-control"), "private, no-store");
    let body = res.text();
    let unfolded = unfold(&body);
    assert!(unfolded.contains(NAME) && unfolded.contains(EMAIL));
    assert_eq!(
        ics_lines(&body)
            .iter()
            .filter(|(n, _)| n == "BEGIN")
            .count(),
        4,
        "calendar and three events, cancelled left out"
    );
    // Without the .ics suffix too
    anon.get(first.trim_end_matches(".ics"))
        .await
        .assert_status_ok();

    // A new link revokes the old one
    let second = create_link(&admin).await;
    assert_ne!(first, second);
    let res = anon.get(&first).await;
    res.assert_status_not_found();
    assert_no_personal_data(&res.text());
    anon.get(&second).await.assert_status_ok();

    // Only the hash is stored
    let token = second
        .trim_start_matches("/calendar/admin/")
        .trim_end_matches(".ics");
    let stored: Vec<u8> = sqlx::query_scalar!(
        r#"SELECT calendar_token_hash AS "hash!" FROM users WHERE calendar_token_hash IS NOT NULL"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, EditKey::parse(token).unwrap().hash().as_bytes());

    // Removing the admin removes their link
    sqlx::query!("DELETE FROM users")
        .execute(&pool)
        .await
        .unwrap();
    anon.get(&second).await.assert_status_not_found();
}

fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
    v.sort_unstable();
    v
}

/// The admin feed's texts in each language, English when none is asked for.
#[sqlx::test]
async fn admin_feed_texts_per_language(pool: PgPool) {
    let admin = seed(&pool).await;
    let (anon, _) = create_test_server(pool);
    let link = create_link(&admin).await;

    // A bad token stays a 404 whatever the language
    let unknown = format!("/calendar/admin/{}.ics?lang=fi", EditKey::new().as_str());
    anon.get(&unknown).await.assert_status_not_found();
    let res = anon.get(&format!("{link}?lang=xx")).await;
    res.assert_status_bad_request();
    assert_no_personal_data(&res.text());

    let en = (
        "Pakuvaraus (admin)",
        [
            "Leena Leakcheck (pending)",
            "Leena Leakcheck",
            "Leena Leakcheck [guild] (pending)",
        ],
        [
            "Email: leena.leakcheck@example.org\\nGuild use: no\\nStatus: pending",
            "Email: leena.leakcheck@example.org\\nGuild use: no\\nStatus: approved",
            "Email: leena.leakcheck@example.org\\nGuild use: yes\\nStatus: pending",
        ],
        "Reservation",
        "on",
    );
    let fi = (
        "Pakuvaraus (ylläpito)",
        [
            "Leena Leakcheck (odottaa hyväksyntää)",
            "Leena Leakcheck",
            "Leena Leakcheck [kilta] (odottaa hyväksyntää)",
        ],
        [
            "Sähköposti: leena.leakcheck@example.org\\nKillan käyttöön: ei\\nTila: odottaa hyväksyntää",
            "Sähköposti: leena.leakcheck@example.org\\nKillan käyttöön: ei\\nTila: hyväksytty",
            "Sähköposti: leena.leakcheck@example.org\\nKillan käyttöön: kyllä\\nTila: odottaa hyväksyntää",
        ],
        "Varaus",
        "sivulla",
    );
    for (query, (name, summaries, descriptions, reservation, on)) in
        [("", en), ("?lang=en", en), ("?lang=fi", fi)]
    {
        let res = anon.get(&format!("{link}{query}")).await;
        res.assert_status_ok();
        let lines = ics_lines(&res.text());
        // Sorted, as the admin feed has no fixed order
        let values = |key: &str| -> Vec<String> {
            let mut v: Vec<String> = lines
                .iter()
                .filter(|(n, _)| n == key)
                .map(|(_, v)| v.clone())
                .collect();
            v.sort();
            v
        };
        assert_eq!(values("NAME"), [name], "{query}");
        assert_eq!(values("SUMMARY"), sorted(summaries.to_vec()), "{query}");
        let found = values("DESCRIPTION");
        let (heads, lasts): (Vec<&str>, Vec<&str>) =
            found.iter().map(|d| d.rsplit_once("\\n").unwrap()).unzip();
        assert_eq!(sorted(heads), sorted(descriptions.to_vec()), "{query}");
        for last in lasts {
            let words: Vec<&str> = last.split(' ').collect();
            assert!(
                matches!(words.as_slice(), [r, id, o, url]
                    if *r == reservation && id.parse::<i32>().is_ok() && *o == on
                        && url.ends_with("/admin")),
                "{query}: {last}"
            );
        }
    }
}

/// A name with line breaks stays on one line, so the feed stays valid.
#[sqlx::test]
async fn admin_feed_keeps_names_on_one_line(pool: PgPool) {
    let (admin, _) = create_authed_test_server(pool.clone()).await;
    let mut body = reservation_json("2026-10-12T15:00:00Z", "2026-10-12T18:00:00Z", false);
    body.as_object_mut().unwrap().insert(
        "full_name".into(),
        "Äijä-Öölännö Ääliökäs\r\nÖhman-Pöyhönen\rKäkönen-Jääskeläinen, Jr.".into(),
    );
    add_reservation(
        &pool,
        &serde_json::from_value(body).unwrap(),
        EditKey::new().hash(),
    )
    .await
    .unwrap();

    let feed = admin.get(&create_link(&admin).await).await.text();
    assert!(
        !feed.replace("\r\n", "").contains('\r'),
        "lone CR in:\n{feed}"
    );
    let summary = ics_lines(&feed)
        .into_iter()
        .find(|(n, _)| n == "SUMMARY")
        .unwrap()
        .1;
    assert_eq!(
        summary,
        "Äijä-Öölännö Ääliökäs Öhman-Pöyhönen Käkönen-Jääskeläinen\\, Jr. (pending)"
    );
}

/// Changing the password revokes the calendar link too, so changing it after a
/// suspected compromise also cuts off a link an intruder made.
#[sqlx::test]
async fn password_change_revokes_calendar_link(pool: PgPool) {
    let (admin, _) = create_authed_test_server(pool.clone()).await;
    let (anon, _) = create_test_server(pool);
    let link = create_link(&admin).await;
    anon.get(&link).await.assert_status_ok();

    let res = admin
        .post("/admin/password")
        .form(&serde_json::json!({
            "old_password": ADMIN_PASS,
            "password": "newAdminPass456",
            "password_again": "newAdminPass456",
        }))
        .await;
    assert_eq!(res.header("location"), "/admin", "password changed");
    anon.get(&link).await.assert_status_not_found();
}

/// The 409 for an overlapping request names nobody.
#[sqlx::test]
async fn conflict_response_has_no_personal_data(pool: PgPool) {
    seed(&pool).await;
    let (server, _) = create_test_server(pool);
    // The submitter's details must not be echoed either
    let mut body = reservation_json("2026-10-12T16:00:00Z", "2026-10-12T17:00:00Z", false);
    let submitter = [
        ("full_name", "Sakari Submitter"),
        ("email", "sakari.submitter@example.net"),
        ("address", "Lähettäjänkuja 7"),
        ("phone_number", "+358409876543"),
    ];
    for (key, value) in submitter {
        body.as_object_mut()
            .unwrap()
            .insert(key.into(), value.into());
    }
    let res = server.post("/reservations").json(&body).await;
    res.assert_status(reqwest::StatusCode::CONFLICT);
    let text = res.text();
    assert_no_personal_data(&text);
    for (_, value) in submitter {
        assert!(!text.contains(value), "{value:?} echoed in {text}");
    }
}

/// A link request authorized before a password change can't store its token
/// after the change, or it would outlive the change.
#[sqlx::test]
async fn stale_session_cannot_set_calendar_token(pool: PgPool) {
    create_admin(&pool).await;
    let before = get_user_by_name(&pool, ADMIN_USER).await.unwrap().unwrap();
    let new_hash = get_password_hash("newAdminPass456".to_string().into())
        .await
        .unwrap();
    set_password(&pool, before.id, new_hash)
        .await
        .unwrap()
        .ok_or(())
        .unwrap();

    let token = EditKey::new();
    let outcome = set_calendar_token(&pool, before.id, &before.password, &token.hash())
        .await
        .unwrap();
    assert!(
        outcome.ok_or(()).is_err(),
        "stale password snapshot accepted"
    );
    let stored: Option<Vec<u8>> = sqlx::query_scalar!(
        "SELECT calendar_token_hash FROM users WHERE id = $1",
        before.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, None);

    // The current password still works
    let now = get_user_by_name(&pool, ADMIN_USER).await.unwrap().unwrap();
    set_calendar_token(&pool, now.id, &now.password, &token.hash())
        .await
        .unwrap()
        .ok_or(())
        .unwrap();
}
