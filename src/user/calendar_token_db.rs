use sqlx::PgPool;

use crate::{db::DbError, reservation::types::EditKeyHash};

/// Replaces the user's calendar token, revoking the previous one.
pub async fn set_calendar_token(
    db_pool: &PgPool,
    user_id: i32,
    hash: &EditKeyHash,
) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE users SET calendar_token_hash = $1 WHERE id = $2",
        hash.as_bytes().as_slice(),
        user_id,
    )
    .execute(db_pool)
    .await?;
    Ok(())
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
