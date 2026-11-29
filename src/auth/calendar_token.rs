use sqlx::PgPool;

use crate::{
    auth::auth_session::AdminCap,
    db::DbError,
    reservation::{
        get_reservations_db::get_reservations,
        types::{EditKey, Reservation},
    },
    user::calendar_token_db::calendar_token_exists,
};

/// Every reservation, if `token` is an admin's current calendar token.
///
/// Calendar apps can't log in, so the token stands in for a session, but only
/// for reading: the admin capability stays inside this function.
pub async fn reservations_for_calendar_token(
    db_pool: &PgPool,
    token: &EditKey,
) -> Result<Option<Vec<Reservation>>, DbError> {
    if !calendar_token_exists(db_pool, &token.hash()).await? {
        return Ok(None);
    }
    let cap = AdminCap::without_session();
    Ok(Some(get_reservations(&cap, db_pool).await?))
}
