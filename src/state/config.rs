#[derive(Clone, Debug)]
pub struct AppConfig {
    pub base_url: String,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let base_url = std::env::var("BASE_URL").unwrap_or_else(|_| "127.0.0.1:3000".to_string());

        Self { base_url }
    }
}
