use chrono::{DateTime, Utc};
use sqlx::postgres::PgPool;

use crate::{
    auth::auth_session::AdminCap,
    db::DbError,
    reservation::types::{
        EditKeyHash, OwnReservation, OwnReservationRow, Reservation, ReservationItem,
    },
};

pub async fn get_reservations(
    _cap: &AdminCap<'_>,
    db_pool: &PgPool,
) -> Result<Vec<Reservation>, DbError> {
    let res = sqlx::query_as!(
        Reservation,
        r#"
        SELECT id, full_name AS "full_name: _", email AS "email: _", start_time, end_time, internal, approved, cancelled
        FROM reservations
        "#
    )
        .fetch_all(db_pool)
        .await?;
    Ok(res)
}

/// Non-cancelled reservations overlapping `[from, to)`, ordered by start, without
/// personal data. A missing bound leaves that side open.
pub async fn get_busy_slots(
    db_pool: &PgPool,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
) -> Result<Vec<ReservationItem>, DbError> {
    let res = sqlx::query_as!(
        ReservationItem,
        r#"
        SELECT id, start_time, end_time, internal, approved
        FROM reservations
        WHERE NOT cancelled
            AND ($1::timestamptz IS NULL OR end_time > $1)
            AND ($2::timestamptz IS NULL OR start_time < $2)
            -- An empty or reversed range overlaps nothing
            AND ($1::timestamptz IS NULL OR $2::timestamptz IS NULL OR $1 < $2)
        ORDER BY start_time, id
        "#,
        from,
        to,
    )
    .fetch_all(db_pool)
    .await?;
    Ok(res)
}

pub async fn get_reservation_by_id(
    _cap: &AdminCap<'_>,
    db_pool: &PgPool,
    id: i32,
) -> Result<Option<Reservation>, DbError> {
    let res = sqlx::query_as!(
        Reservation,
        r#"
        SELECT id, full_name AS "full_name: _", email AS "email: _", start_time, end_time, internal, approved, cancelled
        FROM reservations
        WHERE id = $1
        "#,
        id
    )
    .fetch_optional(db_pool)
    .await?;
    Ok(res)
}

/// Needs no admin capability: the edit key is the requester's proof of access.
pub async fn get_reservation_by_key(
    db_pool: &PgPool,
    key: &EditKeyHash,
) -> Result<Option<OwnReservation>, DbError> {
    let res = sqlx::query_as!(
        OwnReservationRow,
        r#"
        SELECT id, start_time, end_time, internal, approved, cancelled
        FROM reservations
        WHERE edit_key = $1
        "#,
        key.as_bytes().as_slice(),
    )
    .fetch_optional(db_pool)
    .await?;
    Ok(res.map(Into::into))
}
