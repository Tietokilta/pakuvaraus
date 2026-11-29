use crate::db::service::DbService;
use crate::email::service::EmailService;

use super::config::AppConfig;

#[derive(Clone)]
pub struct AppState {
    pub db: DbService,
    pub email: EmailService,
    pub config: AppConfig,
}

impl AppState {
    pub async fn new() -> Self {
        Self {
            db: DbService::create().await,
            email: EmailService::create(),
            config: AppConfig::from_env(),
        }
    }
}
