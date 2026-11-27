use sqlx::PgPool;
use tracing::info;

use crate::auth::types::HashedPassword;
use crate::db::{DbError, ResultExt};
use crate::domain::Username;
use crate::reservation::types::EditKeyHash;
use crate::user::types::User;

pub async fn add_user(
    db_pool: &PgPool,
    username: &Username,
    password: HashedPassword,
) -> Result<User, DbError> {
    info!("Try to create new user: {username}");
    sqlx::query_as!(
        User,
        r#"
        INSERT INTO users (username, password)
        VALUES ($1, $2)
        RETURNING id, username AS "username: _", password AS "password: _", ical_magic_key as "ical_magic_key: _"
        "#,
        username.as_str(),
        password.as_str(),
    )
    .fetch_one(db_pool)
    .await
    .on_constraint("users_username_key", |_| {
        DbError::Constraint("username already taken")
    })
}

pub async fn set_ical_magic_key_for_user(
    db_pool: &PgPool,
    username: &Username,
    key: EditKeyHash,
) -> Result<(), DbError> {
    sqlx::query!(
        r#"
        UPDATE users
        SET ical_magic_key = $1
        WHERE username = $2
        "#,
        key.as_bytes().as_slice(),
        username.as_str(),
    )
    .execute(db_pool)
    .await?;

    Ok(())
}
