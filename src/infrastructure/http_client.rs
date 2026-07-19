use std::time::Duration;

use reqwest::redirect::Policy;

use crate::domain::ProviderError;

pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
pub const DEFAULT_REDIRECT_LIMIT: usize = 5;

pub fn build_default_http_client() -> Result<reqwest::Client, ProviderError> {
    build_http_client(DEFAULT_REQUEST_TIMEOUT)
}

pub fn build_http_client(request_timeout: Duration) -> Result<reqwest::Client, ProviderError> {
    reqwest::Client::builder()
        .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
        .timeout(request_timeout)
        .redirect(Policy::limited(DEFAULT_REDIRECT_LIMIT))
        .user_agent(concat!(
            env!("CARGO_PKG_NAME"),
            "/",
            env!("CARGO_PKG_VERSION")
        ))
        .build()
        .map_err(|_| ProviderError::Connection)
}
