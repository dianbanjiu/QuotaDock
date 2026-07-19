use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use secrecy::{ExposeSecret, SecretString};
use thiserror::Error;
use uuid::Uuid;

use crate::domain::{
    AccountQueryState, GeneralSettings, NotificationSettings, ProviderKind, SubscriptionAccount,
    TrafficUnit,
};
use crate::infrastructure::cache_store::{CacheError, CacheStore};
use crate::infrastructure::config_store::{AppConfig, ConfigError, ConfigStore};
use crate::infrastructure::credential_store::{
    CredentialError, CredentialStore, credential_key_for_account,
};
use crate::infrastructure::http_client::build_http_client;
use crate::infrastructure::notification::build_alert_notifier;
use crate::infrastructure::paths::{AppPaths, PathError};
use crate::providers::just_my_socks::JustMySocksProvider;
use crate::providers::registry::ProviderRegistry;
use crate::services::alert_service::AlertService;
use crate::services::refresh_scheduler::{RefreshExecutor, RefreshScheduleConfig};
use crate::services::startup_service::{
    MemoryStartupIntegration, StartupError, StartupIntegration, WindowsStartupIntegration,
};
use crate::services::state::{AppState, SettingsViewState};
use crate::services::traffic_service::{TrafficService, TrafficServiceError};

pub struct ApplicationService {
    config_store: ConfigStore,
    cache_path: std::path::PathBuf,
    http_client: reqwest::Client,
    credentials: Arc<dyn CredentialStore + Send + Sync>,
    startup: Arc<dyn StartupIntegration>,
    inner: Mutex<ServiceInner>,
}

struct ServiceInner {
    config: AppConfig,
    traffic: Arc<TrafficService>,
    alerts: Arc<AlertService>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SettingsUpdate {
    pub account_name: String,
    pub just_my_socks_query_url: String,
    pub auto_refresh_enabled: bool,
    pub refresh_interval_minutes: u32,
    pub request_timeout_seconds: u32,
    pub traffic_unit: TrafficUnit,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub theme_index: i32,
    pub notifications_enabled: bool,
    pub low_remaining_percent: u8,
    pub notify_after_consecutive_failures: u32,
}

impl std::fmt::Debug for SettingsUpdate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SettingsUpdate")
            .field("account_name", &self.account_name)
            .field("just_my_socks_query_url", &"<redacted>")
            .field("auto_refresh_enabled", &self.auto_refresh_enabled)
            .field("refresh_interval_minutes", &self.refresh_interval_minutes)
            .field("request_timeout_seconds", &self.request_timeout_seconds)
            .field("traffic_unit", &self.traffic_unit)
            .field("start_with_windows", &self.start_with_windows)
            .field("start_minimized", &self.start_minimized)
            .field("close_to_tray", &self.close_to_tray)
            .field("theme_index", &self.theme_index)
            .field("notifications_enabled", &self.notifications_enabled)
            .field("low_remaining_percent", &self.low_remaining_percent)
            .field(
                "notify_after_consecutive_failures",
                &self.notify_after_consecutive_failures,
            )
            .finish()
    }
}

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("path error: {0}")]
    Path(#[from] PathError),

    #[error("configuration error: {0}")]
    Config(#[from] ConfigError),

    #[error("cache error: {0}")]
    Cache(#[from] CacheError),

    #[error("credential error: {0}")]
    Credential(#[from] CredentialError),

    #[error("traffic error: {0}")]
    Traffic(#[from] TrafficServiceError),

    #[error("startup error: {0}")]
    Startup(#[from] StartupError),
}

impl ApplicationService {
    pub fn from_env(
        credentials: Arc<dyn CredentialStore + Send + Sync>,
    ) -> Result<Self, ServiceError> {
        let startup = Arc::new(WindowsStartupIntegration::new()?);
        Self::new_with_startup(AppPaths::from_env()?, credentials, startup)
    }

    pub fn new(
        paths: AppPaths,
        credentials: Arc<dyn CredentialStore + Send + Sync>,
    ) -> Result<Self, ServiceError> {
        Self::new_with_startup(
            paths,
            credentials,
            Arc::new(MemoryStartupIntegration::default()),
        )
    }

    pub fn new_with_startup(
        paths: AppPaths,
        credentials: Arc<dyn CredentialStore + Send + Sync>,
        startup: Arc<dyn StartupIntegration>,
    ) -> Result<Self, ServiceError> {
        let config_store = ConfigStore::new(paths.config_file());
        let mut config = config_store.load_or_default()?;
        let reconciled_startup = startup.reconcile(config.general.start_with_windows)?;
        if config.general.start_with_windows != reconciled_startup {
            config.general.start_with_windows = reconciled_startup;
            config_store.save(&config)?;
        }
        let cache_path = paths.cache_file();
        let http_client = build_http_client().map_err(TrafficServiceError::from)?;
        let traffic = Arc::new(build_traffic_service(
            cache_path.clone(),
            credentials.clone(),
            http_client.clone(),
            config.general.request_timeout_seconds,
        ));
        let alerts = Arc::new(AlertService::new(
            CacheStore::new(cache_path.clone()),
            build_alert_notifier(),
        ));

        Ok(Self {
            config_store,
            cache_path,
            http_client,
            credentials,
            startup,
            inner: Mutex::new(ServiceInner {
                config,
                traffic,
                alerts,
            }),
        })
    }

    pub fn app_state(&self) -> Result<AppState, ServiceError> {
        let inner = self.lock_inner()?;
        self.state_from_config(&inner.config, &inner.traffic)
    }

    pub fn save_settings(&self, update: SettingsUpdate) -> Result<AppState, ServiceError> {
        let mut inner = self.lock_inner()?;
        let old_timeout = inner.config.general.request_timeout_seconds;
        let mut config = inner.config.clone();

        apply_general_settings(&mut config.general, &update);
        apply_notification_settings(&mut config.notifications, &update);
        let account_id = ensure_primary_account(&mut config, update.account_name);

        let credential_change = if !update.just_my_socks_query_url.trim().is_empty() {
            let credential_key = credential_key_for_account(account_id);
            let previous = match self.credentials.load_query_url(&credential_key) {
                Ok(previous) => Some(previous),
                Err(CredentialError::NotFound) => None,
                Err(error) => return Err(error.into()),
            };
            let changed = previous
                .as_ref()
                .is_none_or(|previous| previous.expose_secret() != update.just_my_socks_query_url);
            if changed {
                self.credentials.save_query_url(
                    &credential_key,
                    &SecretString::from(update.just_my_socks_query_url),
                )?;
            }
            if let Some(account) = config.accounts.first_mut() {
                account.credential_key = credential_key.clone();
            }
            changed.then_some((credential_key, previous))
        } else {
            None
        };

        let previous_startup = self.startup.is_enabled()?;
        let startup_changed = previous_startup != config.general.start_with_windows;
        if startup_changed
            && let Err(error) = self.startup.set_enabled(config.general.start_with_windows)
        {
            self.restore_credential(&credential_change)?;
            return Err(error.into());
        }
        if let Err(error) = self.config_store.save(&config) {
            let startup_rollback = if startup_changed {
                self.startup.set_enabled(previous_startup)
            } else {
                Ok(())
            };
            let credential_rollback = self.restore_credential(&credential_change);
            startup_rollback?;
            credential_rollback?;
            return Err(error.into());
        }
        if old_timeout != config.general.request_timeout_seconds {
            inner.traffic = Arc::new(build_traffic_service(
                self.cache_path.clone(),
                self.credentials.clone(),
                self.http_client.clone(),
                config.general.request_timeout_seconds,
            ));
        }
        inner.config = config;
        self.state_from_config(&inner.config, &inner.traffic)
    }

    pub fn set_start_with_windows(&self, enabled: bool) -> Result<AppState, ServiceError> {
        let mut inner = self.lock_inner()?;
        let mut config = inner.config.clone();

        let previous = self.startup.is_enabled()?;
        if previous != enabled {
            self.startup.set_enabled(enabled)?;
        }
        config.general.start_with_windows = enabled;
        if let Err(error) = self.config_store.save(&config) {
            if previous != enabled {
                self.startup.set_enabled(previous)?;
            }
            return Err(error.into());
        }
        inner.config = config;
        self.state_from_config(&inner.config, &inner.traffic)
    }

    pub fn purge_user_data(
        paths: AppPaths,
        credentials: Arc<dyn CredentialStore + Send + Sync>,
    ) -> Result<(), ServiceError> {
        let config_store = ConfigStore::new(paths.config_file());
        match config_store.load() {
            Ok(config) => {
                for account in config.accounts {
                    credentials.delete(&account.credential_key)?;
                }
            }
            Err(ConfigError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }

        remove_dir_if_exists(paths.config_dir())?;
        remove_dir_if_exists(paths.cache_dir())?;
        Ok(())
    }

    pub async fn refresh_primary_account(&self) -> Result<AccountQueryState, ServiceError> {
        let account_id = {
            let inner = self.lock_inner()?;
            let Some(account) = inner.config.accounts.first().cloned() else {
                return Ok(AccountQueryState::NeverFetched);
            };
            account.id
        };
        self.refresh_account_state(account_id).await
    }

    pub async fn refresh_account_state(
        &self,
        account_id: Uuid,
    ) -> Result<AccountQueryState, ServiceError> {
        let (account, traffic, alerts, notification_settings, previous_snapshot) = {
            let inner = self.lock_inner()?;
            let Some(account) = inner
                .config
                .accounts
                .iter()
                .find(|account| account.id == account_id)
                .cloned()
            else {
                return Ok(AccountQueryState::NeverFetched);
            };
            let previous_snapshot = inner.traffic.cached_snapshot(&account)?;
            (
                account,
                inner.traffic.clone(),
                inner.alerts.clone(),
                inner.config.notifications.clone(),
                previous_snapshot,
            )
        };

        match traffic.refresh_account(&account).await {
            Ok(snapshot) => {
                alerts.handle_success(
                    &account,
                    &notification_settings,
                    previous_snapshot.as_ref(),
                    &snapshot,
                )?;
                Ok(AccountQueryState::Available(snapshot))
            }
            Err(error) => {
                traffic.record_failure(&account)?;
                alerts.handle_failure(&account, &notification_settings)?;
                match traffic.cached_snapshot_after_failure(&account)? {
                    Some(snapshot) => Ok(AccountQueryState::Stale {
                        snapshot,
                        last_error: error.to_string(),
                    }),
                    None => Ok(AccountQueryState::Failed {
                        error: error.to_string(),
                    }),
                }
            }
        }
    }

    pub fn schedule_config(&self) -> Result<RefreshScheduleConfig, ServiceError> {
        let inner = self.lock_inner()?;
        Ok(RefreshScheduleConfig {
            accounts: inner
                .config
                .accounts
                .iter()
                .filter(|account| account.enabled)
                .cloned()
                .collect(),
            auto_refresh_enabled: inner.config.general.auto_refresh_enabled,
            refresh_interval: Duration::from_secs(
                u64::from(inner.config.general.refresh_interval_minutes.max(1)) * 60,
            ),
        })
    }

    pub async fn test_connection(&self, query_url: String) -> Result<(), ServiceError> {
        let traffic = {
            let inner = self.lock_inner()?;
            inner.traffic.clone()
        };
        traffic
            .test_just_my_socks_url(SecretString::from(query_url))
            .await?;
        Ok(())
    }

    fn state_from_config(
        &self,
        config: &AppConfig,
        traffic: &TrafficService,
    ) -> Result<AppState, ServiceError> {
        let selected_account = config.accounts.first();
        let account_state = match selected_account {
            Some(account) => match traffic.cached_snapshot(account)? {
                Some(snapshot) => AccountQueryState::Available(snapshot),
                None => AccountQueryState::NeverFetched,
            },
            None => AccountQueryState::NeverFetched,
        };

        Ok(AppState {
            account: account_state,
            selected_account: selected_account.cloned(),
            general_settings: config.general.clone(),
            notification_settings: config.notifications.clone(),
            settings: self.settings_view_state(config),
            status_message: String::new(),
            auto_refresh_paused: false,
            is_refreshing: false,
        })
    }

    fn settings_view_state(&self, config: &AppConfig) -> SettingsViewState {
        let account = config.accounts.first();
        let account_name = account
            .map(|account| account.name.clone())
            .unwrap_or_else(|| "Just My Socks".to_string());
        let query_url = account
            .and_then(|account| {
                self.credentials
                    .load_query_url(&account.credential_key)
                    .ok()
            })
            .map(|secret| secret.expose_secret().to_string())
            .unwrap_or_default();

        SettingsViewState {
            account_name,
            just_my_socks_query_url: query_url,
            query_url_revealed: false,
        }
    }

    fn lock_inner(&self) -> Result<std::sync::MutexGuard<'_, ServiceInner>, ServiceError> {
        self.inner.lock().map_err(|_| {
            ServiceError::Config(ConfigError::Migration(
                "application service lock poisoned".to_string(),
            ))
        })
    }

    fn restore_credential(
        &self,
        change: &Option<(String, Option<SecretString>)>,
    ) -> Result<(), CredentialError> {
        let Some((credential_key, previous)) = change else {
            return Ok(());
        };

        match previous {
            Some(previous) => self.credentials.save_query_url(credential_key, previous),
            None => self.credentials.delete(credential_key),
        }
    }
}

#[async_trait]
impl RefreshExecutor for ApplicationService {
    fn refresh_schedule_config(&self) -> Result<RefreshScheduleConfig, ServiceError> {
        self.schedule_config()
    }

    async fn refresh_account(&self, account_id: Uuid) -> Result<AccountQueryState, ServiceError> {
        self.refresh_account_state(account_id).await
    }

    async fn test_connection(&self, query_url: String) -> Result<(), ServiceError> {
        ApplicationService::test_connection(self, query_url).await
    }

    fn save_settings(&self, update: SettingsUpdate) -> Result<AppState, ServiceError> {
        ApplicationService::save_settings(self, update)
    }

    fn set_start_with_windows(&self, enabled: bool) -> Result<AppState, ServiceError> {
        ApplicationService::set_start_with_windows(self, enabled)
    }
}

fn build_traffic_service(
    cache_path: std::path::PathBuf,
    credentials: Arc<dyn CredentialStore + Send + Sync>,
    http_client: reqwest::Client,
    request_timeout_seconds: u32,
) -> TrafficService {
    let timeout_seconds = u64::from(request_timeout_seconds.max(1));
    let mut registry = ProviderRegistry::new();
    registry.register(Arc::new(JustMySocksProvider::with_request_timeout(
        http_client,
        Duration::from_secs(timeout_seconds),
    )));
    TrafficService::new(registry, CacheStore::new(cache_path), credentials)
}

fn apply_general_settings(general: &mut GeneralSettings, update: &SettingsUpdate) {
    general.auto_refresh_enabled = update.auto_refresh_enabled;
    general.refresh_interval_minutes = update.refresh_interval_minutes.max(1);
    general.request_timeout_seconds = update.request_timeout_seconds.max(1);
    general.traffic_unit = update.traffic_unit;
    general.start_with_windows = update.start_with_windows;
    general.start_minimized = update.start_minimized;
    general.close_to_tray = update.close_to_tray;
    general.theme = match update.theme_index {
        1 => crate::domain::ThemeMode::Light,
        2 => crate::domain::ThemeMode::Dark,
        _ => crate::domain::ThemeMode::System,
    };
}

fn apply_notification_settings(notifications: &mut NotificationSettings, update: &SettingsUpdate) {
    notifications.enabled = update.notifications_enabled;
    notifications.low_remaining_percent = update.low_remaining_percent.min(100);
    notifications.notify_after_consecutive_failures =
        update.notify_after_consecutive_failures.max(1);
}

fn ensure_primary_account(config: &mut AppConfig, account_name: String) -> Uuid {
    if let Some(account) = config.accounts.first_mut() {
        account.name = sanitized_account_name(account_name);
        account.enabled = true;
        account.provider = ProviderKind::JustMySocks;
        return account.id;
    }

    let account_id = Uuid::new_v4();
    config.accounts.push(SubscriptionAccount {
        id: account_id,
        name: sanitized_account_name(account_name),
        provider: ProviderKind::JustMySocks,
        enabled: true,
        credential_key: credential_key_for_account(account_id),
        refresh_interval_minutes: None,
    });
    account_id
}

fn sanitized_account_name(account_name: String) -> String {
    let trimmed = account_name.trim();
    if trimmed.is_empty() {
        "Just My Socks".to_string()
    } else {
        trimmed.to_string()
    }
}

fn remove_dir_if_exists(path: &std::path::Path) -> Result<(), ServiceError> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(ConfigError::Io {
            path: path.to_path_buf(),
            source,
        }
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::infrastructure::credential_store::MemoryCredentialStore;

    #[test]
    fn settings_save_and_restart_loads_account_metadata_and_secret() {
        let roaming = TempDir::new().expect("roaming dir");
        let local = TempDir::new().expect("local dir");
        let paths = AppPaths::from_roots(roaming.path(), local.path());
        let credentials = Arc::new(MemoryCredentialStore::default());
        let service = ApplicationService::new(paths.clone(), credentials.clone()).expect("service");

        service
            .save_settings(SettingsUpdate {
                account_name: "Main JMS".to_string(),
                just_my_socks_query_url: "https://example.test/path?token=secret".to_string(),
                auto_refresh_enabled: false,
                refresh_interval_minutes: 30,
                request_timeout_seconds: 9,
                traffic_unit: TrafficUnit::Binary,
                start_with_windows: true,
                start_minimized: false,
                close_to_tray: true,
                theme_index: 2,
                notifications_enabled: false,
                low_remaining_percent: 15,
                notify_after_consecutive_failures: 4,
            })
            .expect("save settings");

        let restarted = ApplicationService::new(paths, credentials).expect("restart service");
        let state = restarted.app_state().expect("state");

        assert_eq!(state.settings.account_name, "Main JMS");
        assert_eq!(
            state.settings.just_my_socks_query_url,
            "https://example.test/path?token=secret"
        );
        assert_eq!(state.general_settings.refresh_interval_minutes, 30);
        assert_eq!(state.general_settings.traffic_unit, TrafficUnit::Binary);
        assert_eq!(state.notification_settings.low_remaining_percent, 15);
    }

    #[test]
    fn start_with_windows_toggle_updates_service_state() {
        let roaming = TempDir::new().expect("roaming dir");
        let local = TempDir::new().expect("local dir");
        let paths = AppPaths::from_roots(roaming.path(), local.path());
        let credentials = Arc::new(MemoryCredentialStore::default());
        let startup = Arc::new(MemoryStartupIntegration::default());
        let service =
            ApplicationService::new_with_startup(paths, credentials, startup).expect("service");

        let enabled = service
            .set_start_with_windows(true)
            .expect("enable startup");
        let disabled = service
            .set_start_with_windows(false)
            .expect("disable startup");

        assert!(enabled.general_settings.start_with_windows);
        assert!(!disabled.general_settings.start_with_windows);
    }

    #[test]
    fn failed_config_save_rolls_back_startup_change() {
        let roaming = TempDir::new().expect("roaming dir");
        let local = TempDir::new().expect("local dir");
        let paths = AppPaths::from_roots(roaming.path(), local.path());
        let credentials = Arc::new(MemoryCredentialStore::default());
        let startup = Arc::new(MemoryStartupIntegration::default());
        let service =
            ApplicationService::new_with_startup(paths.clone(), credentials, startup.clone())
                .expect("service");
        block_config_directory(&paths);

        let result = service.set_start_with_windows(true);

        assert!(result.is_err());
        assert!(!startup.is_enabled().expect("startup state"));
        assert!(
            !service
                .app_state()
                .expect("service state")
                .general_settings
                .start_with_windows
        );
    }

    #[test]
    fn failed_config_save_rolls_back_credential_and_startup_changes() {
        let roaming = TempDir::new().expect("roaming dir");
        let local = TempDir::new().expect("local dir");
        let paths = AppPaths::from_roots(roaming.path(), local.path());
        let credentials = Arc::new(MemoryCredentialStore::default());
        let startup = Arc::new(MemoryStartupIntegration::default());
        let service = ApplicationService::new_with_startup(
            paths.clone(),
            credentials.clone(),
            startup.clone(),
        )
        .expect("service");
        service
            .save_settings(settings_update(
                "https://example.test/traffic?token=original",
                false,
            ))
            .expect("initial settings");
        let credential_key = service
            .app_state()
            .expect("state")
            .selected_account
            .expect("account")
            .credential_key;
        block_config_directory(&paths);

        let result = service.save_settings(settings_update(
            "https://example.test/traffic?token=replacement",
            true,
        ));

        assert!(result.is_err());
        assert_eq!(
            credentials
                .load_query_url(&credential_key)
                .expect("rolled back credential")
                .expose_secret(),
            "https://example.test/traffic?token=original"
        );
        assert!(!startup.is_enabled().expect("startup state"));
    }

    #[test]
    fn startup_reconcile_persists_external_startup_state() {
        let roaming = TempDir::new().expect("roaming dir");
        let local = TempDir::new().expect("local dir");
        let paths = AppPaths::from_roots(roaming.path(), local.path());
        let credentials = Arc::new(MemoryCredentialStore::default());
        let startup = Arc::new(MemoryStartupIntegration::default());
        startup.set_enabled(true).expect("external startup state");

        let service = ApplicationService::new_with_startup(
            paths.clone(),
            credentials.clone(),
            startup.clone(),
        )
        .expect("service");
        let state = service.app_state().expect("state");
        let restarted =
            ApplicationService::new_with_startup(paths, credentials, startup).expect("restart");

        assert!(state.general_settings.start_with_windows);
        assert!(
            restarted
                .app_state()
                .expect("restarted state")
                .general_settings
                .start_with_windows
        );
    }

    #[test]
    fn purge_user_data_removes_config_cache_and_credentials() {
        let roaming = TempDir::new().expect("roaming dir");
        let local = TempDir::new().expect("local dir");
        let paths = AppPaths::from_roots(roaming.path(), local.path());
        let credentials = Arc::new(MemoryCredentialStore::default());
        let service = ApplicationService::new(paths.clone(), credentials.clone()).expect("service");

        service
            .save_settings(SettingsUpdate {
                account_name: "Main JMS".to_string(),
                just_my_socks_query_url: "https://example.test/path?token=secret".to_string(),
                auto_refresh_enabled: false,
                refresh_interval_minutes: 30,
                request_timeout_seconds: 9,
                traffic_unit: TrafficUnit::Binary,
                start_with_windows: false,
                start_minimized: false,
                close_to_tray: true,
                theme_index: 2,
                notifications_enabled: false,
                low_remaining_percent: 15,
                notify_after_consecutive_failures: 4,
            })
            .expect("save settings");
        let credential_key = service
            .app_state()
            .expect("state")
            .selected_account
            .expect("account")
            .credential_key;

        assert!(credentials.contains(&credential_key));

        ApplicationService::purge_user_data(paths.clone(), credentials.clone()).expect("purge");

        assert!(!paths.config_dir().exists());
        assert!(!paths.cache_dir().exists());
        assert!(!credentials.contains(&credential_key));
    }

    fn settings_update(query_url: &str, start_with_windows: bool) -> SettingsUpdate {
        SettingsUpdate {
            account_name: "Main JMS".to_string(),
            just_my_socks_query_url: query_url.to_string(),
            auto_refresh_enabled: true,
            refresh_interval_minutes: 60,
            request_timeout_seconds: 15,
            traffic_unit: TrafficUnit::Decimal,
            start_with_windows,
            start_minimized: true,
            close_to_tray: true,
            theme_index: 0,
            notifications_enabled: true,
            low_remaining_percent: 20,
            notify_after_consecutive_failures: 3,
        }
    }

    fn block_config_directory(paths: &AppPaths) {
        std::fs::remove_dir_all(paths.config_dir()).expect("remove config directory");
        std::fs::write(paths.config_dir(), "blocks directory recreation")
            .expect("replace config directory with file");
    }
}
