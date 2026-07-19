use secrecy::SecretString;
use thiserror::Error;
use uuid::Uuid;

use crate::domain::{ProviderKind, TrafficSnapshot};

/// Unsaved account data passed between Presentation and Services.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountDraft {
    pub account_id: Option<Uuid>,
    pub provider: ProviderKind,
    pub name: String,
    pub query_url: String,
    pub enabled: bool,
}

impl std::fmt::Debug for AccountDraft {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AccountDraft")
            .field("account_id", &self.account_id)
            .field("provider", &self.provider)
            .field("name", &self.name)
            .field("query_url", &"<redacted>")
            .field("enabled", &self.enabled)
            .finish()
    }
}

impl Default for AccountDraft {
    fn default() -> Self {
        Self {
            account_id: None,
            provider: ProviderKind::JustMySocks,
            name: "Just My Socks".to_string(),
            query_url: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AccountValidationError {
    #[error("Account name is required")]
    NameRequired,

    #[error("Account name must not exceed 64 characters")]
    NameTooLong,

    #[error("Query URL is required")]
    QueryUrlRequired,

    #[error("Query URL is invalid")]
    QueryUrlInvalid,

    #[error("Query URL must use HTTP or HTTPS")]
    QueryUrlScheme,
}

pub(crate) struct ValidatedAccountDraft {
    pub account_id: Option<Uuid>,
    pub provider: ProviderKind,
    pub name: String,
    pub query_url: SecretString,
    pub enabled: bool,
}

impl AccountDraft {
    pub(crate) fn validate(self) -> Result<ValidatedAccountDraft, AccountValidationError> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err(AccountValidationError::NameRequired);
        }
        if name.chars().count() > 64 {
            return Err(AccountValidationError::NameTooLong);
        }

        let query_url = self.query_url.trim();
        if query_url.is_empty() {
            return Err(AccountValidationError::QueryUrlRequired);
        }
        let parsed =
            url::Url::parse(query_url).map_err(|_| AccountValidationError::QueryUrlInvalid)?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(AccountValidationError::QueryUrlScheme);
        }
        if parsed.host_str().is_none() {
            return Err(AccountValidationError::QueryUrlInvalid);
        }

        Ok(ValidatedAccountDraft {
            account_id: self.account_id,
            provider: self.provider,
            name,
            query_url: SecretString::from(query_url.to_string()),
            enabled: self.enabled,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionTestResult {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub remaining_bytes: u64,
}

impl From<&TrafficSnapshot> for ConnectionTestResult {
    fn from(snapshot: &TrafficSnapshot) -> Self {
        Self {
            total_bytes: snapshot.total_bytes,
            used_bytes: snapshot.used_bytes,
            remaining_bytes: snapshot.remaining_bytes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_new_jms_account_and_trims_name() {
        let draft = AccountDraft {
            name: "  Primary  ".to_string(),
            query_url: "https://example.test/traffic".to_string(),
            ..AccountDraft::default()
        };

        let validated = draft.validate().expect("valid draft");

        assert_eq!(validated.name, "Primary");
        assert_eq!(validated.provider, ProviderKind::JustMySocks);
    }

    #[test]
    fn validates_edit_with_existing_id() {
        let account_id = Uuid::new_v4();
        let draft = AccountDraft {
            account_id: Some(account_id),
            query_url: "http://example.test/traffic".to_string(),
            ..AccountDraft::default()
        };

        assert_eq!(
            draft.validate().expect("valid edit").account_id,
            Some(account_id)
        );
    }

    #[test]
    fn rejects_empty_account_name() {
        assert_eq!(
            draft(" ", "https://example.test").validate().err(),
            Some(AccountValidationError::NameRequired)
        );
    }

    #[test]
    fn rejects_empty_query_url() {
        assert_eq!(
            draft("Primary", " ").validate().err(),
            Some(AccountValidationError::QueryUrlRequired)
        );
    }

    #[test]
    fn rejects_invalid_query_url() {
        assert_eq!(
            draft("Primary", "not a url").validate().err(),
            Some(AccountValidationError::QueryUrlInvalid)
        );
    }

    #[test]
    fn only_allows_http_and_https_query_urls() {
        assert_eq!(
            draft("Primary", "ftp://example.test/traffic")
                .validate()
                .err(),
            Some(AccountValidationError::QueryUrlScheme)
        );
        assert!(
            draft("Primary", "http://example.test/traffic")
                .validate()
                .is_ok()
        );
        assert!(
            draft("Primary", "https://example.test/traffic")
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn debug_output_redacts_query_url() {
        let rendered = format!(
            "{:?}",
            draft("Primary", "https://example.test/traffic?token=secret")
        );

        assert!(rendered.contains("<redacted>"));
        assert!(!rendered.contains("token=secret"));
    }

    fn draft(name: &str, query_url: &str) -> AccountDraft {
        AccountDraft {
            name: name.to_string(),
            query_url: query_url.to_string(),
            ..AccountDraft::default()
        }
    }
}
