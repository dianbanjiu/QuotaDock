use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

use crate::domain::{GeneralSettings, NotificationSettings, SubscriptionAccount};

pub const CURRENT_CONFIG_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    pub schema_version: u32,
    pub general: GeneralSettings,
    pub notifications: NotificationSettings,
    pub accounts: Vec<SubscriptionAccount>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_CONFIG_SCHEMA_VERSION,
            general: GeneralSettings::default(),
            notifications: NotificationSettings::default(),
            accounts: Vec::new(),
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("configuration IO error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("configuration JSON is invalid at {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("unsupported configuration schema version {0}")]
    UnsupportedSchemaVersion(u32),

    #[error("migration error: {0}")]
    Migration(String),
}

pub trait ConfigMigration: Send + Sync {
    #[allow(clippy::wrong_self_convention)]
    fn from_version(&self) -> u32;
    fn to_version(&self) -> u32;
    fn migrate(&self, value: Value) -> Result<Value, ConfigError>;
}

#[derive(Default)]
pub struct ConfigMigrator {
    migrations: Vec<Box<dyn ConfigMigration + Send + Sync>>,
}

impl ConfigMigrator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_migration(mut self, migration: Box<dyn ConfigMigration + Send + Sync>) -> Self {
        self.migrations.push(migration);
        self
    }

    pub fn migrate_to_current(&self, mut value: Value) -> Result<Value, ConfigError> {
        let mut version = schema_version(&value).unwrap_or(CURRENT_CONFIG_SCHEMA_VERSION);

        while version < CURRENT_CONFIG_SCHEMA_VERSION {
            let migration = self
                .migrations
                .iter()
                .find(|migration| migration.from_version() == version)
                .ok_or(ConfigError::UnsupportedSchemaVersion(version))?;

            value = migration.migrate(value)?;
            version = migration.to_version();
            set_schema_version(&mut value, version);
        }

        if version > CURRENT_CONFIG_SCHEMA_VERSION {
            return Err(ConfigError::UnsupportedSchemaVersion(version));
        }

        Ok(value)
    }
}

pub struct ConfigStore {
    path: PathBuf,
    migrator: ConfigMigrator,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            migrator: ConfigMigrator::new(),
        }
    }

    pub fn with_migrator(path: PathBuf, migrator: ConfigMigrator) -> Self {
        Self { path, migrator }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load_or_default(&self) -> Result<AppConfig, ConfigError> {
        match self.load() {
            Ok(config) => Ok(config),
            Err(ConfigError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                let config = AppConfig::default();
                self.save(&config)?;
                Ok(config)
            }
            Err(primary_error) => match self.restore_from_backup() {
                Ok(Some(config)) => Ok(config),
                Ok(None) => {
                    self.preserve_corrupt_file()?;
                    Ok(AppConfig::default())
                }
                Err(_) => {
                    self.preserve_corrupt_file()?;
                    Ok(AppConfig::default())
                }
            }
            .map_err(|fallback_error| match fallback_error {
                ConfigError::Io { .. } | ConfigError::Json { .. } => primary_error,
                other => other,
            }),
        }
    }

    pub fn load(&self) -> Result<AppConfig, ConfigError> {
        let bytes = fs::read(&self.path).map_err(|source| ConfigError::Io {
            path: self.path.clone(),
            source,
        })?;
        self.decode(&bytes, &self.path)
    }

    pub fn save(&self, config: &AppConfig) -> Result<(), ConfigError> {
        atomic_write_json(&self.path, config)
    }

    fn decode(&self, bytes: &[u8], path: &Path) -> Result<AppConfig, ConfigError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|source| ConfigError::Json {
            path: path.to_path_buf(),
            source,
        })?;
        let value = self.migrator.migrate_to_current(value)?;

        serde_json::from_value(value).map_err(|source| ConfigError::Json {
            path: path.to_path_buf(),
            source,
        })
    }

    fn restore_from_backup(&self) -> Result<Option<AppConfig>, ConfigError> {
        let backup_path = backup_path(&self.path);
        if !backup_path.exists() {
            return Ok(None);
        }

        let bytes = fs::read(&backup_path).map_err(|source| ConfigError::Io {
            path: backup_path.clone(),
            source,
        })?;
        let config = self.decode(&bytes, &backup_path)?;
        self.save(&config)?;
        fs::copy(&self.path, &backup_path).map_err(|source| ConfigError::Io {
            path: backup_path,
            source,
        })?;
        Ok(Some(config))
    }

    fn preserve_corrupt_file(&self) -> Result<(), ConfigError> {
        if !self.path.exists() {
            return Ok(());
        }

        let corrupt_path = self.path.with_extension("json.corrupt");
        if corrupt_path.exists() {
            return Ok(());
        }

        fs::rename(&self.path, &corrupt_path).map_err(|source| ConfigError::Io {
            path: corrupt_path,
            source,
        })
    }
}

pub fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| ConfigError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    let tmp_path = path.with_extension("json.tmp");
    let bak_path = backup_path(path);
    let serialized = serde_json::to_vec_pretty(value).map_err(|source| ConfigError::Json {
        path: path.to_path_buf(),
        source,
    })?;

    {
        let mut file = File::create(&tmp_path).map_err(|source| ConfigError::Io {
            path: tmp_path.clone(),
            source,
        })?;
        file.write_all(&serialized)
            .and_then(|_| file.flush())
            .and_then(|_| file.sync_all())
            .map_err(|source| ConfigError::Io {
                path: tmp_path.clone(),
                source,
            })?;
    }

    if path.exists() {
        replace_existing_file(path, &tmp_path, &bak_path)
    } else {
        fs::rename(&tmp_path, path).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })
    }
}

#[cfg(windows)]
fn replace_existing_file(path: &Path, tmp_path: &Path, bak_path: &Path) -> Result<(), ConfigError> {
    use std::os::windows::ffi::OsStrExt;

    use windows::Win32::Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW};
    use windows::core::PCWSTR;

    if bak_path.exists() {
        fs::remove_file(bak_path).map_err(|source| ConfigError::Io {
            path: bak_path.to_path_buf(),
            source,
        })?;
    }

    let path_wide = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let tmp_wide = tmp_path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let bak_wide = bak_path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();

    unsafe {
        ReplaceFileW(
            PCWSTR(path_wide.as_ptr()),
            PCWSTR(tmp_wide.as_ptr()),
            PCWSTR(bak_wide.as_ptr()),
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
    }
    .map_err(|source| ConfigError::Io {
        path: path.to_path_buf(),
        source: std::io::Error::from_raw_os_error(source.code().0),
    })
}

#[cfg(not(windows))]
fn replace_existing_file(path: &Path, tmp_path: &Path, bak_path: &Path) -> Result<(), ConfigError> {
    fs::copy(path, bak_path).map_err(|source| ConfigError::Io {
        path: bak_path.to_path_buf(),
        source,
    })?;
    fs::rename(tmp_path, path).map_err(|source| ConfigError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

fn schema_version(value: &Value) -> Option<u32> {
    value
        .get("schema_version")
        .and_then(Value::as_u64)
        .and_then(|version| u32::try_from(version).ok())
}

fn set_schema_version(value: &mut Value, version: u32) {
    if let Value::Object(object) = value {
        object.insert("schema_version".to_string(), json!(version));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;
    use tempfile::TempDir;
    use uuid::Uuid;

    use super::*;
    use crate::domain::{ProviderKind, ThemeMode};

    #[test]
    fn creates_default_config_on_first_start() {
        let temp = TempDir::new().expect("temp dir");
        let store = ConfigStore::new(temp.path().join("config.json"));

        let config = store.load_or_default().expect("default config");

        assert_eq!(config, AppConfig::default());
        assert!(store.path().exists());
    }

    #[test]
    fn writes_and_reads_normal_config() {
        let temp = TempDir::new().expect("temp dir");
        let store = ConfigStore::new(temp.path().join("config.json"));
        let mut config = AppConfig::default();
        config.general.theme = ThemeMode::Dark;
        config.accounts.push(account("credential-key"));

        store.save(&config).expect("save config");
        let loaded = store.load().expect("load config");

        assert_eq!(loaded, config);
    }

    #[test]
    fn completes_missing_fields_with_defaults() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("config.json");
        fs::write(
            &path,
            r#"{"schema_version":1,"general":{"start_minimized":false},"accounts":[]}"#,
        )
        .expect("write partial config");

        let loaded = ConfigStore::new(path).load().expect("load partial config");

        assert!(!loaded.general.start_minimized);
        assert!(loaded.general.close_to_tray);
        assert_eq!(loaded.notifications, NotificationSettings::default());
    }

    #[test]
    fn corrupt_config_is_preserved_and_safe_default_is_used() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("config.json");
        fs::write(&path, "{not valid").expect("write corrupt config");

        let loaded = ConfigStore::new(path.clone())
            .load_or_default()
            .expect("fallback config");

        assert_eq!(loaded, AppConfig::default());
        assert!(path.with_extension("json.corrupt").exists());
    }

    #[test]
    fn restores_from_backup_when_primary_is_corrupt() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("config.json");
        let mut backup = AppConfig::default();
        backup.general.theme = ThemeMode::Light;

        fs::write(&path, "{not valid").expect("write corrupt config");
        fs::write(
            path.with_extension("json.bak"),
            serde_json::to_string_pretty(&backup).expect("serialize backup"),
        )
        .expect("write backup");

        let loaded = ConfigStore::new(path.clone())
            .load_or_default()
            .expect("restore");

        assert_eq!(loaded, backup);
        let restored_backup = ConfigStore::new(path.with_extension("json.bak"))
            .load()
            .expect("restored backup remains valid");
        assert_eq!(restored_backup, backup);
    }

    #[test]
    fn atomic_write_replaces_file_and_leaves_backup() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("config.json");
        let store = ConfigStore::new(path.clone());

        let first = AppConfig::default();
        store.save(&first).expect("save first");

        let mut second = first.clone();
        second.general.auto_refresh_enabled = false;
        store.save(&second).expect("save second");

        let loaded = store.load().expect("load second");
        assert_eq!(loaded, second);
        let backup = ConfigStore::new(path.with_extension("json.bak"))
            .load()
            .expect("load backup");
        assert_eq!(backup, first);
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn migration_framework_runs_ordered_migration() {
        struct ZeroToOne;

        impl ConfigMigration for ZeroToOne {
            fn from_version(&self) -> u32 {
                0
            }

            fn to_version(&self) -> u32 {
                1
            }

            fn migrate(&self, mut value: Value) -> Result<Value, ConfigError> {
                if let Value::Object(object) = &mut value {
                    object.insert("general".to_string(), json!({}));
                    object.insert("notifications".to_string(), json!({}));
                    object.insert("accounts".to_string(), json!([]));
                }
                Ok(value)
            }
        }

        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("config.json");
        fs::write(&path, r#"{"schema_version":0}"#).expect("write old config");

        let migrator = ConfigMigrator::new().with_migration(Box::new(ZeroToOne));
        let loaded = ConfigStore::with_migrator(path, migrator)
            .load()
            .expect("migrate config");

        assert_eq!(loaded.schema_version, CURRENT_CONFIG_SCHEMA_VERSION);
    }

    #[test]
    fn config_file_does_not_contain_query_url() {
        let temp = TempDir::new().expect("temp dir");
        let path = temp.path().join("config.json");
        let mut config = AppConfig::default();
        config.accounts.push(account("account-secret-key"));

        ConfigStore::new(path.clone()).save(&config).expect("save");

        let contents = fs::read_to_string(path).expect("read config");
        assert!(!contents.contains("https://example.test/path?token=secret"));
        assert!(contents.contains("account-secret-key"));
    }

    fn account(credential_key: &str) -> SubscriptionAccount {
        SubscriptionAccount {
            id: Uuid::new_v4(),
            name: "JMS".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: credential_key.to_string(),
            refresh_interval_minutes: None,
        }
    }
}
