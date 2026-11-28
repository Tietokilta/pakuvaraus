use pakuvaraus::reservation::{
    add_reservation_db::add_reservation,
    types::{EditKey, Reservation},
};
use serde_json::{Value, json};
use sqlx::PgPool;

pub fn valid_hetu() -> String {
    hetu::generate_by_pattern_with_any_checksum(&hetu::SsnPattern::default()).unwrap()
}

pub fn valid_create_reservation_json() -> Value {
    json!({
        "full_name": "Temeu Teekkari",
        "address": "Konemiehentie 2",
        "email": "teemu.teekkari@aalto.fi",
        "phone_number": "+358931580001",
        "hetu": valid_hetu(),
        "start_time": "2026-10-12T15:00:00Z",
        "end_time": "2026-10-12T18:00:00Z",
        "internal": false,
        "used_outside_finland": false
    })
}

/// Sets `key` in a JSON object.
pub fn set(v: &mut Value, key: &str, value: impl Into<Value>) {
    v.as_object_mut()
        .expect("a JSON object")
        .insert(key.to_owned(), value.into());
}

/// A valid reservation request for the given RFC 3339 time range.
pub fn reservation_json(start: &str, end: &str, internal: bool) -> Value {
    let mut v = valid_create_reservation_json();
    set(&mut v, "start_time", start);
    set(&mut v, "end_time", end);
    set(&mut v, "internal", internal);
    v
}

/// Inserts a reservation directly into the database, bypassing the API.
pub async fn insert_reservation(
    pool: &PgPool,
    start: &str,
    end: &str,
    internal: bool,
) -> Reservation {
    add_reservation(
        pool,
        &serde_json::from_value(reservation_json(start, end, internal)).unwrap(),
        EditKey::new().hash(),
    )
    .await
    .expect("adding reservation to db to work")
}
