use std::str::FromStr;

use reqwest::Url;

use crate::reservation::types::EditKey;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub base_url: String,
    /// Page on the guild website that shows one reservation by its edit key.
    /// Unset until the website has that page; pakuvaraus's own cancel page is
    /// used meanwhile.
    pub reservation_page_url: Option<ReservationPageUrl>,
}

/// A web address whose path the edit key can be added to.
#[derive(Clone, Debug)]
pub struct ReservationPageUrl(Url);

impl FromStr for ReservationPageUrl {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut url: Url = s.parse().map_err(|_| "is not an absolute URL")?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err("is not an http or https URL");
        }
        // The key would end up in these instead of in the path
        if url.query().is_some() || url.fragment().is_some() {
            return Err("has a query or a fragment");
        }
        // The link goes into emails as it is
        if !url.username().is_empty() || url.password().is_some() {
            return Err("has a username or a password");
        }
        let path = url.path().trim_end_matches('/').to_owned();
        url.set_path(&path);
        Ok(Self(url))
    }
}

impl ReservationPageUrl {
    fn link(&self, key: &EditKey) -> String {
        let mut link = self.0.clone();
        link.path_segments_mut()
            .expect("an http(s) URL has a path")
            .pop_if_empty()
            .push(key.as_str());
        link.into()
    }
}

impl AppConfig {
    pub fn from_env() -> Self {
        let base_url = std::env::var("BASE_URL").unwrap_or_else(|_| "127.0.0.1:3000".to_string());
        let reservation_page_url = std::env::var("RESERVATION_PAGE_URL")
            .ok()
            .filter(|url| !url.is_empty())
            .map(|url| url.parse().expect("RESERVATION_PAGE_URL env is not usable"));

        Self {
            base_url,
            reservation_page_url,
        }
    }

    /// Link for the confirmation email, where the requester views and cancels
    /// the reservation. Opening it never cancels anything, so email link
    /// scanners that follow it change nothing.
    pub fn reservation_link(&self, key: &EditKey) -> String {
        self.reservation_page_url.as_ref().map_or_else(
            || {
                format!(
                    "{}/reservations/cancel/{}",
                    self.base_url.trim_end_matches('/'),
                    key.as_str()
                )
            },
            |page| page.link(key),
        )
    }
}
