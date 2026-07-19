use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::domain::{TrafficAlertLevel, TrafficSnapshot};
use crate::infrastructure::config_store::{ConfigError, atomic_write_json};

pub const CURRENT_CACHE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppCache {
    pub schema_version: u32,
    pub accounts: HashMap<Uuid, AccountCacheEntry>,
}

impl Default for AppCache {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_CACHE_SCHEMA_VERSION,
            accounts: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AccountCacheEntry {
    pub snapshot: Option<TrafficSnapshot>,
    pub consecutive_failures: u32,
    pub last_alert_level: TrafficAlertLevel,
    pub failure_notification_sent: bool,
}

impl Default for AccountCacheEntry {
    fn default() -> Self {
        Self {
            snapshot: None,
            consecutive_failures: 0,
            last_alert_level: TrafficAlertLevel::Normal,
            failure_notification_sent: false,
        }
    }
}

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("cache IO error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("cache JSON is invalid at {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("unsupported cache schema version {0}")]
    UnsupportedSchemaVersion(u32),
}

pub struct CacheStore {
    path: PathBuf,
}

impl CacheStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load_or_default(&self) -> Result<AppCache, CacheError> {
        match self.load() {
            Ok(cache) => Ok(cache),
            Err(CacheError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                Ok(AppCache::default())
            }
            Err(error) => Err(error),
        }
    }

    pub fn load(&self) -> Result<AppCache, CacheError> {
        let bytes = fs::read(&self.path).map_err(|source| CacheError::Io {
            path: self.path.clone(),
            source,
        })?;
        let cache: AppCache =
            serde_json::from_slice(&bytes).map_err(|source| CacheError::Json {
                path: self.path.clone(),
                source,
            })?;

        if cache.schema_version != CURRENT_CACHE_SCHEMA_VERSION {
            return Err(CacheError::UnsupportedSchemaVersion(cache.schema_version));
        }

        Ok(cache)
    }

    pub fn save(&self, cache: &AppCache) -> Result<(), CacheError> {
        atomic_write_json(&self.path, cache).map_err(cache_error_from_config)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

fn cache_error_from_config(error: ConfigError) -> CacheError {
    match error {
        ConfigError::Io { path, source } => CacheError::Io { path, source },
        ConfigError::Json { path, source } => CacheError::Json { path, source },
        ConfigError::UnsupportedSchemaVersion(version) => {
            CacheError::UnsupportedSchemaVersion(version)
        }
        ConfigError::Migration(message) => CacheError::Json {
            path: PathBuf::from("<migration>"),
            source: serde_json::Error::io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                message,
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chrono::Utc;
    use tempfile::TempDir;
    use uuid::Uuid;

    use super::*;
    use crate::domain::{ProviderKind, SnapshotSource};

    #[test]
    fn missing_cache_loads_as_default() {
        let temp = TempDir::new().expect("temp dir");
        let store = CacheStore::new(temp.path().join("cache.json"));

        let cache = store.load_or_default().expect("default cache");

        assert_eq!(cache, AppCache::default());
        assert!(!store.path().exists());
    }

    #[test]
    fn writes_and_reads_cache() {
        let temp = TempDir::new().expect("temp dir");
        let store = CacheStore::new(temp.path().join("cache.json"));
        let account_id = Uuid::new_v4();
        let mut cache = AppCache::default();
        cache.accounts.insert(
            account_id,
            AccountCacheEntry {
                snapshot: Some(snapshot(account_id)),
                consecutive_failures: 2,
                last_alert_level: TrafficAlertLevel::Low,
                failure_notification_sent: true,
            },
        );

        store.save(&cache).expect("save cache");
        let loaded = store.load().expect("load cache");

        assert_eq!(loaded, cache);
    }

    #[test]
    fn cache_file_does_not_contain_query_url() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("cache.json");
        let account_id = Uuid::new_v4();
        let mut cache = AppCache::default();
        cache.accounts.insert(
            account_id,
            AccountCacheEntry {
                snapshot: Some(snapshot(account_id)),
                consecutive_failures: 0,
                last_alert_level: TrafficAlertLevel::Normal,
                failure_notification_sent: false,
            },
        );

        CacheStore::new(path.clone())
            .save(&cache)
            .expect("save cache");

        let contents = fs::read_to_string(path).expect("read cache");
        assert!(!contents.contains("https://example.test/path?token=secret"));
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
            fetched_at: Utc::now(),
            source: SnapshotSource::Network,
        }
    }
}
