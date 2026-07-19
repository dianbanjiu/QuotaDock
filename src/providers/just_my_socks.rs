use std::time::Duration;

use async_trait::async_trait;
use chrono::{Local, Utc};
use secrecy::ExposeSecret;
use serde::Deserialize;
use serde_json::Value;
use tracing::{debug, info};
use url::Url;

use crate::domain::{
    ProviderCredential, ProviderError, ProviderKind, SnapshotSource, SubscriptionAccount,
    SubscriptionProvider, TrafficSnapshot, estimated_next_reset_datetime,
};

const MAX_RESPONSE_BYTES: usize = 64 * 1024;
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub struct JustMySocksProvider {
    client: reqwest::Client,
    request_timeout: Duration,
}

#[derive(Debug, Deserialize)]
struct JustMySocksResponse {
    monthly_bw_limit_b: u64,
    bw_counter_b: u64,
    bw_reset_day_of_month: u8,
}

impl JustMySocksProvider {
    pub fn new(client: reqwest::Client) -> Self {
        Self::with_request_timeout(client, DEFAULT_REQUEST_TIMEOUT)
    }

    pub fn with_request_timeout(client: reqwest::Client, request_timeout: Duration) -> Self {
        Self {
            client,
            request_timeout,
        }
    }

    fn parse_query_url(credential: &ProviderCredential) -> Result<Url, ProviderError> {
        let ProviderCredential::JustMySocks { query_url } = credential;
        let url = Url::parse(query_url.expose_secret()).map_err(|_| ProviderError::InvalidUrl)?;

        if !matches!(url.scheme(), "http" | "https") {
            return Err(ProviderError::InvalidUrl);
        }

        Ok(url)
    }

    async fn read_limited_body(response: &mut reqwest::Response) -> Result<Vec<u8>, ProviderError> {
        let mut body = Vec::new();

        while let Some(chunk) = response.chunk().await.map_err(classify_reqwest_error)? {
            if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                return Err(ProviderError::ResponseTooLarge);
            }

            body.extend_from_slice(&chunk);
        }

        Ok(body)
    }

    fn decode_response(bytes: &[u8]) -> Result<JustMySocksResponse, ProviderError> {
        let value: Value =
            serde_json::from_slice(bytes).map_err(|_| ProviderError::InvalidResponse)?;

        for field in [
            "monthly_bw_limit_b",
            "bw_counter_b",
            "bw_reset_day_of_month",
        ] {
            if value.get(field).is_none() {
                return Err(ProviderError::MissingField);
            }
        }

        serde_json::from_value(value).map_err(|_| ProviderError::InvalidResponse)
    }

    fn build_snapshot(
        account: &SubscriptionAccount,
        response: JustMySocksResponse,
    ) -> Result<TrafficSnapshot, ProviderError> {
        if response.monthly_bw_limit_b == 0 {
            return Err(ProviderError::InvalidTrafficData);
        }

        if !(1..=31).contains(&response.bw_reset_day_of_month) {
            return Err(ProviderError::InvalidResetDay);
        }

        let total_bytes = response.monthly_bw_limit_b;
        let used_bytes = response.bw_counter_b;
        let remaining_bytes = total_bytes.saturating_sub(used_bytes);

        Ok(TrafficSnapshot {
            account_id: account.id,
            provider: ProviderKind::JustMySocks,
            total_bytes,
            used_bytes,
            remaining_bytes,
            usage_ratio: used_bytes as f64 / total_bytes as f64,
            remaining_ratio: remaining_bytes as f64 / total_bytes as f64,
            reset_day_of_month: Some(response.bw_reset_day_of_month),
            estimated_next_reset_at: estimated_next_reset_datetime(
                Local::now(),
                response.bw_reset_day_of_month,
            ),
            fetched_at: Utc::now(),
            source: SnapshotSource::Network,
        })
    }
}

#[async_trait]
impl SubscriptionProvider for JustMySocksProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::JustMySocks
    }

    async fn validate(&self, credential: &ProviderCredential) -> Result<(), ProviderError> {
        Self::parse_query_url(credential).map(|_| ())
    }

    async fn fetch_traffic(
        &self,
        account: &SubscriptionAccount,
        credential: &ProviderCredential,
    ) -> Result<TrafficSnapshot, ProviderError> {
        let url = Self::parse_query_url(credential)?;
        let host = url.host_str().unwrap_or("<unknown>").to_owned();

        debug!(provider = "just_my_socks", host, "fetching traffic");

        let mut response = self
            .client
            .get(url)
            .timeout(self.request_timeout)
            .send()
            .await
            .map_err(classify_reqwest_error)?;

        let status = response.status();
        if !status.is_success() {
            info!(
                provider = "just_my_socks",
                host,
                status = status.as_u16(),
                "traffic fetch returned non-success status"
            );
            return Err(ProviderError::HttpStatus(status.as_u16()));
        }

        let bytes = Self::read_limited_body(&mut response).await?;
        let decoded = Self::decode_response(&bytes)?;
        Self::build_snapshot(account, decoded)
    }
}

fn classify_reqwest_error(error: reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        ProviderError::Timeout
    } else if error.is_connect() {
        ProviderError::Connection
    } else {
        ProviderError::InvalidResponse
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use reqwest::redirect::Policy;
    use secrecy::SecretString;
    use tracing::{Dispatch, Level};
    use tracing_subscriber::fmt::MakeWriter;
    use uuid::Uuid;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    #[tokio::test]
    async fn fetches_normal_response() {
        let snapshot = fetch_with_body(
            r#"{"monthly_bw_limit_b":100000000000,"bw_counter_b":24437851490,"bw_reset_day_of_month":6}"#,
        )
        .await
        .expect("normal response should parse");

        assert_eq!(snapshot.total_bytes, 100000000000);
        assert_eq!(snapshot.used_bytes, 24437851490);
        assert_eq!(snapshot.remaining_bytes, 75562148510);
        assert_ratio(snapshot.usage_ratio, 0.2443785149);
        assert_ratio(snapshot.remaining_ratio, 0.7556214851);
        assert_eq!(snapshot.reset_day_of_month, Some(6));
        assert!(snapshot.estimated_next_reset_at.is_some());
        assert_eq!(snapshot.source, SnapshotSource::Network);
    }

    #[tokio::test]
    async fn handles_zero_used_bytes() {
        let snapshot = fetch_with_body(
            r#"{"monthly_bw_limit_b":1000,"bw_counter_b":0,"bw_reset_day_of_month":1}"#,
        )
        .await
        .expect("zero usage should be valid");

        assert_eq!(snapshot.remaining_bytes, 1000);
        assert_ratio(snapshot.usage_ratio, 0.0);
        assert_ratio(snapshot.remaining_ratio, 1.0);
    }

    #[tokio::test]
    async fn handles_used_bytes_equal_to_total() {
        let snapshot = fetch_with_body(
            r#"{"monthly_bw_limit_b":1000,"bw_counter_b":1000,"bw_reset_day_of_month":1}"#,
        )
        .await
        .expect("full usage should be valid");

        assert_eq!(snapshot.remaining_bytes, 0);
        assert_ratio(snapshot.usage_ratio, 1.0);
        assert_ratio(snapshot.remaining_ratio, 0.0);
    }

    #[tokio::test]
    async fn handles_used_bytes_greater_than_total() {
        let snapshot = fetch_with_body(
            r#"{"monthly_bw_limit_b":1000,"bw_counter_b":1250,"bw_reset_day_of_month":1}"#,
        )
        .await
        .expect("over usage should be valid");

        assert_eq!(snapshot.remaining_bytes, 0);
        assert_ratio(snapshot.usage_ratio, 1.25);
        assert_ratio(snapshot.remaining_ratio, 0.0);
    }

    #[tokio::test]
    async fn rejects_zero_total_bytes() {
        assert_fetch_error(
            r#"{"monthly_bw_limit_b":0,"bw_counter_b":0,"bw_reset_day_of_month":1}"#,
            ProviderError::InvalidTrafficData,
        )
        .await;
    }

    #[tokio::test]
    async fn rejects_missing_field() {
        assert_fetch_error(
            r#"{"monthly_bw_limit_b":1000,"bw_counter_b":1}"#,
            ProviderError::MissingField,
        )
        .await;
    }

    #[tokio::test]
    async fn rejects_field_type_error() {
        assert_fetch_error(
            r#"{"monthly_bw_limit_b":"1000","bw_counter_b":1,"bw_reset_day_of_month":1}"#,
            ProviderError::InvalidResponse,
        )
        .await;
    }

    #[tokio::test]
    async fn rejects_reset_day_zero() {
        assert_fetch_error(
            r#"{"monthly_bw_limit_b":1000,"bw_counter_b":1,"bw_reset_day_of_month":0}"#,
            ProviderError::InvalidResetDay,
        )
        .await;
    }

    #[tokio::test]
    async fn rejects_reset_day_thirty_two() {
        assert_fetch_error(
            r#"{"monthly_bw_limit_b":1000,"bw_counter_b":1,"bw_reset_day_of_month":32}"#,
            ProviderError::InvalidResetDay,
        )
        .await;
    }

    #[tokio::test]
    async fn maps_http_404() {
        assert_status_error(404, ProviderError::HttpStatus(404)).await;
    }

    #[tokio::test]
    async fn maps_http_500() {
        assert_status_error(500, ProviderError::HttpStatus(500)).await;
    }

    #[tokio::test]
    async fn maps_request_timeout() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/traffic"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_millis(200))
                    .set_body_string(
                        r#"{"monthly_bw_limit_b":1000,"bw_counter_b":1,"bw_reset_day_of_month":1}"#,
                    ),
            )
            .mount(&server)
            .await;

        let provider = provider_with_timeout(Duration::from_millis(20));
        let error = provider
            .fetch_traffic(&account(), &credential(&server))
            .await
            .expect_err("delayed response should time out");

        assert_eq!(error, ProviderError::Timeout);
    }

    #[tokio::test]
    async fn rejects_non_json() {
        assert_fetch_error("not json", ProviderError::InvalidResponse).await;
    }

    #[tokio::test]
    async fn rejects_html_response() {
        assert_fetch_error(
            "<html><body>error</body></html>",
            ProviderError::InvalidResponse,
        )
        .await;
    }

    #[tokio::test]
    async fn rejects_oversized_response() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/traffic"))
            .respond_with(
                ResponseTemplate::new(200).set_body_string("x".repeat(MAX_RESPONSE_BYTES + 1)),
            )
            .mount(&server)
            .await;

        let error = provider()
            .fetch_traffic(&account(), &credential(&server))
            .await
            .expect_err("oversized body should be rejected");

        assert_eq!(error, ProviderError::ResponseTooLarge);
    }

    #[tokio::test]
    async fn error_display_does_not_include_sensitive_url() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/traffic"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let full_url = format!("{}/traffic?token=top-secret", server.uri());
        let credential = ProviderCredential::JustMySocks {
            query_url: SecretString::from(full_url.as_str()),
        };

        let error = provider()
            .fetch_traffic(&account(), &credential)
            .await
            .expect_err("server error should be surfaced");

        let displayed = error.to_string();
        assert!(!displayed.contains("top-secret"));
        assert!(!displayed.contains(&full_url));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn logs_do_not_include_sensitive_url_or_query_parameters() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/traffic"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;
        let full_url = format!("{}/traffic?token=top-secret", server.uri());
        let credential = ProviderCredential::JustMySocks {
            query_url: SecretString::from(full_url.as_str()),
        };
        let logs = SharedLogs::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(Level::DEBUG)
            .with_ansi(false)
            .with_writer(logs.clone())
            .finish();
        let dispatch = Dispatch::new(subscriber);
        let _guard = tracing::dispatcher::set_default(&dispatch);
        let _ = provider().fetch_traffic(&account(), &credential).await;

        let rendered = logs.render();
        assert!(rendered.contains("127.0.0.1"));
        assert!(!rendered.contains("top-secret"));
        assert!(!rendered.contains("/traffic"));
        assert!(!rendered.contains(&full_url));
    }

    async fn fetch_with_body(body: &str) -> Result<TrafficSnapshot, ProviderError> {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/traffic"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&server)
            .await;

        provider()
            .fetch_traffic(&account(), &credential(&server))
            .await
    }

    async fn assert_fetch_error(body: &str, expected: ProviderError) {
        let error = fetch_with_body(body)
            .await
            .expect_err("response should be rejected");

        assert_eq!(error, expected);
    }

    async fn assert_status_error(status: u16, expected: ProviderError) {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/traffic"))
            .respond_with(ResponseTemplate::new(status))
            .mount(&server)
            .await;

        let error = provider()
            .fetch_traffic(&account(), &credential(&server))
            .await
            .expect_err("HTTP status should be rejected");

        assert_eq!(error, expected);
    }

    fn provider() -> JustMySocksProvider {
        JustMySocksProvider::new(
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(15))
                .redirect(Policy::limited(5))
                .build()
                .expect("test HTTP client should build"),
        )
    }

    fn provider_with_timeout(timeout: Duration) -> JustMySocksProvider {
        JustMySocksProvider::with_request_timeout(
            reqwest::Client::builder()
                .connect_timeout(timeout)
                .redirect(Policy::limited(5))
                .build()
                .expect("test HTTP client should build"),
            timeout,
        )
    }

    fn credential(server: &MockServer) -> ProviderCredential {
        let url = format!("{}/traffic?token=top-secret", server.uri());
        ProviderCredential::JustMySocks {
            query_url: SecretString::from(url.as_str()),
        }
    }

    fn account() -> SubscriptionAccount {
        SubscriptionAccount {
            id: Uuid::new_v4(),
            name: "JMS test".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: "test-credential".to_string(),
            refresh_interval_minutes: None,
        }
    }

    fn assert_ratio(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < f64::EPSILON,
            "expected {expected}, got {actual}"
        );
    }

    #[derive(Clone, Default)]
    struct SharedLogs {
        bytes: Arc<Mutex<Vec<u8>>>,
    }

    impl SharedLogs {
        fn render(&self) -> String {
            match self.bytes.lock() {
                Ok(bytes) => String::from_utf8_lossy(&bytes).to_string(),
                Err(_) => String::new(),
            }
        }
    }

    impl<'writer> MakeWriter<'writer> for SharedLogs {
        type Writer = SharedLogWriter;

        fn make_writer(&'writer self) -> Self::Writer {
            SharedLogWriter {
                bytes: self.bytes.clone(),
            }
        }
    }

    struct SharedLogWriter {
        bytes: Arc<Mutex<Vec<u8>>>,
    }

    impl io::Write for SharedLogWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let mut bytes = self
                .bytes
                .lock()
                .map_err(|_| io::Error::other("log buffer lock poisoned"))?;
            bytes.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
}
