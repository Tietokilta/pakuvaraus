use sqlx::PgPool;

use crate::{auth::auth_session::AdminCap, db::DbError, reservation::types::EditKey};

/// The admin capability for a calendar feed token, if an admin's current token
/// is `token`. Calendar apps can't log in, so the token stands in for a session.
pub async fn admin_cap_from_calendar_token(
    db_pool: &PgPool,
    token: &EditKey,
) -> Result<Option<AdminCap<'static>>, DbError> {
    let hash = token.hash();
    let exists = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM users WHERE calendar_token_hash = $1) AS "exists!""#,
        hash.as_bytes().as_slice(),
    )
    .fetch_one(db_pool)
    .await?;
    Ok(exists.then(AdminCap::without_session))
}
