use serde::Deserialize;

use crate::{auth::types::HashedPassword, domain::Username, reservation::types::EditKeyHash};

#[derive(Clone, sqlx::FromRow)]
pub struct User {
    pub id: i32,
    pub username: Username,
    pub password: HashedPassword,
    pub ical_magic_key: Option<EditKeyHash>,
}

#[derive(Deserialize)]
pub struct UserDataObject {
    pub id: i32,
    pub username: String,
}
