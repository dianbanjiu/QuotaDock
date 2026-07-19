use std::sync::Arc;

use secrecy::SecretString;
use thiserror::Error;

use crate::domain::{
    ProviderCredential, ProviderError, ProviderKind, SnapshotSource, SubscriptionAccount,
    TrafficAlertLevel, TrafficSnapshot,
};
use crate::infrastructure::cache_store::{AccountCacheEntry, CacheError, CacheStore};
use crate::infrastructure::credential_store::{CredentialError, CredentialStore};
use crate::providers::registry::ProviderRegistry;

pub struct TrafficService {
    registry: ProviderRegistry,
    cache_store: CacheStore,
    credentials: Arc<dyn CredentialStore + Send + Sync>,
}

#[derive(Debug, Error)]
pub enum TrafficServiceError {
    #[error("credential error: {0}")]
    Credential(#[from] CredentialError),

    #[error("provider error: {0}")]
    Provider(#[from] ProviderError),

    #[error("cache error: {0}")]
    Cache(#[from] CacheError),
}

impl TrafficService {
    pub fn new(
        registry: ProviderRegistry,
        cache_store: CacheStore,
        credentials: Arc<dyn CredentialStore + Send + Sync>,
    ) -> Self {
        Self {
            registry,
            cache_store,
            credentials,
        }
    }

    pub fn cached_snapshot(
        &self,
        account: &SubscriptionAccount,
    ) -> Result<Option<TrafficSnapshot>, CacheError> {
        Ok(self
            .cache_store
            .load_or_default()?
            .accounts
            .get(&account.id)
            .and_then(|entry| entry.snapshot.clone())
            .map(as_cache_snapshot))
    }

    pub async fn refresh_account(
        &self,
        account: &SubscriptionAccount,
    ) -> Result<TrafficSnapshot, TrafficServiceError> {
        let credential = self.load_credential(account)?;
        let provider = self.registry.get(account.provider)?;
        let snapshot = provider.fetch_traffic(account, &credential).await?;
        self.record_success(&snapshot)?;
        Ok(snapshot)
    }

    pub async fn test_just_my_socks_url(
        &self,
        query_url: SecretString,
    ) -> Result<TrafficSnapshot, TrafficServiceError> {
        let provider = self.registry.get(ProviderKind::JustMySocks)?;
        let account = SubscriptionAccount {
            id: uuid::Uuid::new_v4(),
            name: "Connection test".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: "connection-test".to_string(),
            refresh_interval_minutes: None,
        };
        let credential = ProviderCredential::JustMySocks { query_url };
        let snapshot = provider.fetch_traffic(&account, &credential).await?;
        Ok(snapshot)
    }

    fn load_credential(
        &self,
        account: &SubscriptionAccount,
    ) -> Result<ProviderCredential, CredentialError> {
        let query_url = self.credentials.load_query_url(&account.credential_key)?;
        Ok(match account.provider {
            ProviderKind::JustMySocks => ProviderCredential::JustMySocks { query_url },
        })
    }

    fn record_success(&self, snapshot: &TrafficSnapshot) -> Result<(), CacheError> {
        let mut cache = self.cache_store.load_or_default()?;
        let last_alert_level = cache
            .accounts
            .get(&snapshot.account_id)
            .map(|entry| entry.last_alert_level)
            .unwrap_or(TrafficAlertLevel::Normal);
        cache.accounts.insert(
            snapshot.account_id,
            AccountCacheEntry {
                snapshot: Some(snapshot.clone()),
                consecutive_failures: 0,
                last_alert_level,
                failure_notification_sent: false,
            },
        );
        self.cache_store.save(&cache)
    }

    pub fn record_failure(
        &self,
        account: &SubscriptionAccount,
    ) -> Result<AccountCacheEntry, CacheError> {
        let mut cache = self.cache_store.load_or_default()?;
        let mut entry = cache.accounts.remove(&account.id).unwrap_or_default();
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        cache.accounts.insert(account.id, entry.clone());
        self.cache_store.save(&cache)?;
        Ok(entry)
    }

    pub fn cached_snapshot_after_failure(
        &self,
        account: &SubscriptionAccount,
    ) -> Result<Option<TrafficSnapshot>, CacheError> {
        self.cached_snapshot(account)
    }
}

fn as_cache_snapshot(mut snapshot: TrafficSnapshot) -> TrafficSnapshot {
    snapshot.source = SnapshotSource::Cache;
    snapshot
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use secrecy::SecretString;
    use tempfile::TempDir;
    use uuid::Uuid;

    use super::*;
    use crate::domain::{SnapshotSource, SubscriptionProvider};
    use crate::infrastructure::cache_store::AppCache;
    use crate::infrastructure::credential_store::{
        CredentialStore, MemoryCredentialStore, credential_key_for_account,
    };

    struct StubProvider {
        snapshot: TrafficSnapshot,
    }

    #[async_trait]
    impl SubscriptionProvider for StubProvider {
        fn kind(&self) -> ProviderKind {
            ProviderKind::JustMySocks
        }

        async fn validate(&self, _credential: &ProviderCredential) -> Result<(), ProviderError> {
            Ok(())
        }

        async fn fetch_traffic(
            &self,
            _account: &SubscriptionAccount,
            _credential: &ProviderCredential,
        ) -> Result<TrafficSnapshot, ProviderError> {
            Ok(self.snapshot.clone())
        }
    }

    #[tokio::test]
    async fn successful_refresh_clears_consecutive_failures() {
        let temp = TempDir::new().expect("temp dir");
        let cache_path = temp.path().join("cache.json");
        let account_id = Uuid::new_v4();
        let snapshot = snapshot(account_id);
        let mut cache = AppCache::default();
        cache.accounts.insert(
            account_id,
            AccountCacheEntry {
                snapshot: Some(snapshot.clone()),
                consecutive_failures: 3,
                last_alert_level: TrafficAlertLevel::Low,
                failure_notification_sent: true,
            },
        );
        CacheStore::new(cache_path.clone())
            .save(&cache)
            .expect("save cache");

        let credentials = Arc::new(MemoryCredentialStore::default());
        let account = account(account_id);
        credentials
            .save_query_url(
                &account.credential_key,
                &SecretString::from("https://example.test/traffic"),
            )
            .expect("save credential");
        let mut registry = ProviderRegistry::new();
        registry.register(Arc::new(StubProvider { snapshot }));
        let service =
            TrafficService::new(registry, CacheStore::new(cache_path.clone()), credentials);

        service
            .refresh_account(&account)
            .await
            .expect("refresh account");

        let loaded = CacheStore::new(cache_path)
            .load()
            .expect("load refreshed cache");
        let entry = loaded.accounts.get(&account_id).expect("cache entry");
        assert_eq!(entry.consecutive_failures, 0);
        assert_eq!(entry.last_alert_level, TrafficAlertLevel::Low);
        assert!(!entry.failure_notification_sent);
    }

    fn account(id: Uuid) -> SubscriptionAccount {
        SubscriptionAccount {
            id,
            name: "Test".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: credential_key_for_account(id),
            refresh_interval_minutes: None,
        }
    }

    fn snapshot(account_id: Uuid) -> TrafficSnapshot {
        TrafficSnapshot {
            account_id,
            provider: ProviderKind::JustMySocks,
            total_bytes: 1000,
            used_bytes: 400,
            remaining_bytes: 600,
            usage_ratio: 0.4,
            remaining_ratio: 0.6,
            reset_day_of_month: Some(6),
            estimated_next_reset_at: None,
            fetched_at: chrono::Utc::now(),
            source: SnapshotSource::Network,
        }
    }
}
