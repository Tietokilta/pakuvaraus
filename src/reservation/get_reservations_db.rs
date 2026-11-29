use sqlx::postgres::PgPool;

use crate::{
    auth::auth_session::AdminCap,
    db::DbError,
    reservation::types::{EditKeyHash, Reservation, ReservationItem},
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

pub async fn get_reservation_items(
    db_pool: &PgPool,
) -> Result<Vec<ReservationItem>, DbError> {
    let res = sqlx::query_as!(
        ReservationItem,
        r#"
        SELECT start_time, end_time
        FROM reservations
        "#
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

pub async fn get_reservation_item_by_edit_key(
    db_pool: &PgPool,
    key: &EditKeyHash,
) -> Result<Option<ReservationItem>, DbError> {
    let res = sqlx::query_as!(
        ReservationItem,
        r#"
        SELECT start_time, end_time
        FROM reservations
        WHERE edit_key = $1
        "#,
        key.as_bytes().as_slice(),
    )
    .fetch_optional(db_pool)
    .await?;
    Ok(res)
}
