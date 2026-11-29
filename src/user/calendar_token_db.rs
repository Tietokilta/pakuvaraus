use sqlx::PgPool;

use crate::{
    auth::types::HashedPassword,
    db::{DbError, UpdateOutcome},
    reservation::types::EditKeyHash,
};

/// Replaces the user's calendar token, revoking the previous one.
///
/// Only while the password is still `password`, the one the session logged in
/// with. A password change clears the token, so a request authorized before
/// the change must not set a new one after it.
pub async fn set_calendar_token(
    db_pool: &PgPool,
    user_id: i32,
    password: &HashedPassword,
    hash: &EditKeyHash,
) -> Result<UpdateOutcome, DbError> {
    let res = sqlx::query!(
        "UPDATE users SET calendar_token_hash = $1 WHERE id = $2 AND password = $3",
        hash.as_bytes().as_slice(),
        user_id,
        password.as_str(),
    )
    .execute(db_pool)
    .await?;
    Ok(UpdateOutcome::from(res))
}

pub async fn has_calendar_token(db_pool: &PgPool, user_id: i32) -> Result<bool, DbError> {
    let has = sqlx::query_scalar!(
        r#"SELECT calendar_token_hash IS NOT NULL AS "has!" FROM users WHERE id = $1"#,
        user_id,
    )
    .fetch_optional(db_pool)
    .await?;
    Ok(has.unwrap_or(false))
}

pub async fn calendar_token_exists(db_pool: &PgPool, hash: &EditKeyHash) -> Result<bool, DbError> {
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM users WHERE calendar_token_hash = $1) AS "exists!""#,
        hash.as_bytes().as_slice(),
    )
    .fetch_one(db_pool)
    .await?;
    Ok(exists)
}
