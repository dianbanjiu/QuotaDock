use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use tracing::{debug, error, info};
use uuid::Uuid;

use crate::domain::{AccountQueryState, SubscriptionAccount};
use crate::services::ServiceError;
use crate::services::account_service::{AccountDraft, ConnectionTestResult};
use crate::services::app_service::SettingsUpdate;
use crate::services::state::AppState;

pub type RefreshSchedulerEventHandler = Arc<dyn Fn(RefreshSchedulerEvent) + Send + Sync>;

#[derive(Clone)]
pub struct RefreshScheduleConfig {
    pub accounts: Vec<SubscriptionAccount>,
    pub auto_refresh_enabled: bool,
    pub refresh_interval: Duration,
}

#[derive(Debug, Clone)]
pub enum RefreshSchedulerEvent {
    RefreshStarted(Uuid),
    RefreshFinished {
        account_id: Uuid,
        query_state: AccountQueryState,
    },
    SettingsReloaded,
    Paused,
    Resumed,
    ConnectionTestFinished(Result<ConnectionTestResult, String>),
    AccountSaveFinished(Result<AppState, String>),
    AccountDeleteFinished(Result<AppState, String>),
    AccountEnabledFinished(Result<AppState, String>),
    SettingsSaveFinished(Result<AppState, String>),
    StartupChangeFinished(Result<AppState, String>),
    Stopped,
    Error(String),
}

#[derive(Clone, PartialEq, Eq)]
pub enum SchedulerCommand {
    RefreshNow(Uuid),
    RefreshAll,
    ReloadSettings,
    TestConnection(AccountDraft),
    SaveAccount(AccountDraft),
    DeleteAccount(Uuid),
    SetAccountEnabled(Uuid, bool),
    SaveSettings(SettingsUpdate),
    SetStartWithWindows(bool),
    Pause,
    Resume,
    Shutdown,
}

impl std::fmt::Debug for SchedulerCommand {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RefreshNow(account_id) => formatter
                .debug_tuple("RefreshNow")
                .field(account_id)
                .finish(),
            Self::RefreshAll => formatter.write_str("RefreshAll"),
            Self::ReloadSettings => formatter.write_str("ReloadSettings"),
            Self::TestConnection(_) => formatter
                .debug_tuple("TestConnection")
                .field(&"<redacted>")
                .finish(),
            Self::SaveAccount(draft) => formatter.debug_tuple("SaveAccount").field(draft).finish(),
            Self::DeleteAccount(account_id) => formatter
                .debug_tuple("DeleteAccount")
                .field(account_id)
                .finish(),
            Self::SetAccountEnabled(account_id, enabled) => formatter
                .debug_tuple("SetAccountEnabled")
                .field(account_id)
                .field(enabled)
                .finish(),
            Self::SaveSettings(update) => {
                formatter.debug_tuple("SaveSettings").field(update).finish()
            }
            Self::SetStartWithWindows(enabled) => formatter
                .debug_tuple("SetStartWithWindows")
                .field(enabled)
                .finish(),
            Self::Pause => formatter.write_str("Pause"),
            Self::Resume => formatter.write_str("Resume"),
            Self::Shutdown => formatter.write_str("Shutdown"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshSchedulerOptions {
    pub startup_delay: Duration,
}

impl Default for RefreshSchedulerOptions {
    fn default() -> Self {
        Self {
            startup_delay: Duration::from_secs(5),
        }
    }
}

#[async_trait]
pub trait RefreshExecutor: Send + Sync {
    fn refresh_schedule_config(&self) -> Result<RefreshScheduleConfig, ServiceError>;
    async fn refresh_account(&self, account_id: Uuid) -> Result<AccountQueryState, ServiceError>;
    async fn test_account_connection(
        &self,
        draft: AccountDraft,
    ) -> Result<ConnectionTestResult, ServiceError>;
    fn save_account(&self, draft: AccountDraft) -> Result<AppState, ServiceError>;
    fn delete_account(&self, account_id: Uuid) -> Result<AppState, ServiceError>;
    fn set_account_enabled(
        &self,
        account_id: Uuid,
        enabled: bool,
    ) -> Result<AppState, ServiceError>;
    fn save_settings(&self, update: SettingsUpdate) -> Result<AppState, ServiceError>;
    fn set_start_with_windows(&self, enabled: bool) -> Result<AppState, ServiceError>;
}

pub struct RefreshScheduler {
    sender: mpsc::UnboundedSender<RuntimeMessage>,
    worker: Option<JoinHandle<()>>,
}

impl RefreshScheduler {
    pub fn start(
        executor: Arc<dyn RefreshExecutor>,
        events: RefreshSchedulerEventHandler,
        options: RefreshSchedulerOptions,
    ) -> Self {
        let (sender, receiver) = mpsc::unbounded_channel();
        let thread_sender = sender.clone();
        let worker = std::thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    events(RefreshSchedulerEvent::Error(format!(
                        "scheduler runtime failed: {error}"
                    )));
                    return;
                }
            };

            runtime.block_on(run_scheduler(
                executor,
                events,
                thread_sender,
                receiver,
                options,
            ));
        });

        Self {
            sender,
            worker: Some(worker),
        }
    }

    pub fn refresh_now(&self, account_id: Uuid) {
        self.send_command(SchedulerCommand::RefreshNow(account_id));
    }

    pub fn refresh_all(&self) {
        self.send_command(SchedulerCommand::RefreshAll);
    }

    pub fn reload_settings(&self) {
        self.send_command(SchedulerCommand::ReloadSettings);
    }

    pub fn test_connection(&self, query_url: String) {
        self.test_account_connection(AccountDraft {
            query_url,
            ..AccountDraft::default()
        });
    }

    pub fn test_account_connection(&self, draft: AccountDraft) {
        self.send_command(SchedulerCommand::TestConnection(draft));
    }

    pub fn save_account(&self, draft: AccountDraft) {
        self.send_command(SchedulerCommand::SaveAccount(draft));
    }

    pub fn delete_account(&self, account_id: Uuid) {
        self.send_command(SchedulerCommand::DeleteAccount(account_id));
    }

    pub fn set_account_enabled(&self, account_id: Uuid, enabled: bool) {
        self.send_command(SchedulerCommand::SetAccountEnabled(account_id, enabled));
    }

    pub fn save_settings(&self, update: SettingsUpdate) {
        self.send_command(SchedulerCommand::SaveSettings(update));
    }

    pub fn set_start_with_windows(&self, enabled: bool) {
        self.send_command(SchedulerCommand::SetStartWithWindows(enabled));
    }

    pub fn pause(&self) {
        self.send_command(SchedulerCommand::Pause);
    }

    pub fn resume(&self) {
        self.send_command(SchedulerCommand::Resume);
    }

    pub fn shutdown(&self) {
        self.send_command(SchedulerCommand::Shutdown);
    }

    fn send_command(&self, command: SchedulerCommand) {
        if self.sender.send(RuntimeMessage::Command(command)).is_err() {
            debug!("refresh scheduler command ignored because scheduler is stopped");
        }
    }
}

impl Drop for RefreshScheduler {
    fn drop(&mut self) {
        self.shutdown();
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            error!("refresh scheduler thread panicked while shutting down");
        }
    }
}

#[derive(Debug)]
enum RuntimeMessage {
    Command(SchedulerCommand),
    RefreshFinished {
        account_id: Uuid,
        query_state: AccountQueryState,
    },
    ConnectionTestFinished(Result<ConnectionTestResult, String>),
}

struct SchedulerRuntime {
    executor: Arc<dyn RefreshExecutor>,
    events: RefreshSchedulerEventHandler,
    sender: mpsc::UnboundedSender<RuntimeMessage>,
    receiver: mpsc::UnboundedReceiver<RuntimeMessage>,
    config: RefreshScheduleConfig,
    refreshing: HashMap<Uuid, tokio::task::AbortHandle>,
    connection_test_running: bool,
    paused: bool,
    next_due: Option<Instant>,
    startup_delay: Duration,
}

async fn run_scheduler(
    executor: Arc<dyn RefreshExecutor>,
    events: RefreshSchedulerEventHandler,
    sender: mpsc::UnboundedSender<RuntimeMessage>,
    receiver: mpsc::UnboundedReceiver<RuntimeMessage>,
    options: RefreshSchedulerOptions,
) {
    let config = match executor.refresh_schedule_config() {
        Ok(config) => config,
        Err(error) => {
            events(RefreshSchedulerEvent::Error(format!(
                "scheduler configuration failed: {error}"
            )));
            RefreshScheduleConfig {
                accounts: Vec::new(),
                auto_refresh_enabled: false,
                refresh_interval: Duration::from_secs(60 * 60),
            }
        }
    };

    let mut runtime = SchedulerRuntime {
        executor,
        events,
        sender,
        receiver,
        next_due: next_due_for(&config, options.startup_delay),
        config,
        refreshing: HashMap::new(),
        connection_test_running: false,
        paused: false,
        startup_delay: options.startup_delay,
    };

    runtime.run().await;
}

impl SchedulerRuntime {
    async fn run(&mut self) {
        loop {
            let should_shutdown = match self.next_due {
                Some(deadline) if !self.paused => {
                    tokio::select! {
                        message = self.receiver.recv() => self.handle_message(message).await,
                        _ = sleep_until(deadline) => {
                            self.handle_auto_refresh_due();
                            false
                        }
                    }
                }
                _ => match self.receiver.recv().await {
                    Some(message) => self.handle_runtime_message(message).await,
                    None => true,
                },
            };

            if should_shutdown {
                break;
            }
        }

        (self.events)(RefreshSchedulerEvent::Stopped);
        info!("refresh scheduler stopped");
    }

    async fn handle_message(&mut self, message: Option<RuntimeMessage>) -> bool {
        match message {
            Some(message) => self.handle_runtime_message(message).await,
            None => true,
        }
    }

    async fn handle_runtime_message(&mut self, message: RuntimeMessage) -> bool {
        match message {
            RuntimeMessage::Command(command) => self.handle_command(command),
            RuntimeMessage::RefreshFinished {
                account_id,
                query_state,
            } => {
                self.refreshing.remove(&account_id);
                (self.events)(RefreshSchedulerEvent::RefreshFinished {
                    account_id,
                    query_state,
                });
                false
            }
            RuntimeMessage::ConnectionTestFinished(result) => {
                self.connection_test_running = false;
                (self.events)(RefreshSchedulerEvent::ConnectionTestFinished(result));
                false
            }
        }
    }

    fn handle_command(&mut self, command: SchedulerCommand) -> bool {
        match command {
            SchedulerCommand::RefreshNow(account_id) => {
                self.start_refresh(account_id);
                false
            }
            SchedulerCommand::RefreshAll => {
                self.start_refresh_all();
                false
            }
            SchedulerCommand::ReloadSettings => {
                self.reload_settings();
                false
            }
            SchedulerCommand::TestConnection(draft) => {
                self.start_connection_test(draft);
                false
            }
            SchedulerCommand::SaveAccount(draft) => {
                let result = self
                    .executor
                    .save_account(draft)
                    .map_err(|error| error.to_string());
                if result.is_ok() {
                    self.reload_settings();
                }
                (self.events)(RefreshSchedulerEvent::AccountSaveFinished(result));
                false
            }
            SchedulerCommand::DeleteAccount(account_id) => {
                let result = self
                    .executor
                    .delete_account(account_id)
                    .map_err(|error| error.to_string());
                if result.is_ok() {
                    self.reload_settings();
                }
                (self.events)(RefreshSchedulerEvent::AccountDeleteFinished(result));
                false
            }
            SchedulerCommand::SetAccountEnabled(account_id, enabled) => {
                let result = self
                    .executor
                    .set_account_enabled(account_id, enabled)
                    .map_err(|error| error.to_string());
                if result.is_ok() {
                    self.reload_settings();
                }
                (self.events)(RefreshSchedulerEvent::AccountEnabledFinished(result));
                false
            }
            SchedulerCommand::SaveSettings(update) => {
                let result = self
                    .executor
                    .save_settings(update)
                    .map_err(|error| error.to_string());
                if result.is_ok() {
                    self.reload_settings();
                }
                (self.events)(RefreshSchedulerEvent::SettingsSaveFinished(result));
                false
            }
            SchedulerCommand::SetStartWithWindows(enabled) => {
                let result = self
                    .executor
                    .set_start_with_windows(enabled)
                    .map_err(|error| error.to_string());
                (self.events)(RefreshSchedulerEvent::StartupChangeFinished(result));
                false
            }
            SchedulerCommand::Pause => {
                self.paused = true;
                self.next_due = None;
                (self.events)(RefreshSchedulerEvent::Paused);
                false
            }
            SchedulerCommand::Resume => {
                self.paused = false;
                self.next_due = next_due_for(&self.config, self.startup_delay);
                (self.events)(RefreshSchedulerEvent::Resumed);
                false
            }
            SchedulerCommand::Shutdown => true,
        }
    }

    fn handle_auto_refresh_due(&mut self) {
        if self.config.auto_refresh_enabled && !self.paused {
            self.start_refresh_all();
            self.next_due = next_due_for(&self.config, self.config.refresh_interval);
        } else {
            self.next_due = None;
        }
    }

    fn reload_settings(&mut self) {
        match self.executor.refresh_schedule_config() {
            Ok(config) => {
                self.config = config;
                let scheduled = self
                    .config
                    .accounts
                    .iter()
                    .filter(|account| account.enabled)
                    .map(|account| account.id)
                    .collect::<HashSet<_>>();
                self.refreshing.retain(|account_id, task| {
                    if scheduled.contains(account_id) {
                        true
                    } else {
                        task.abort();
                        false
                    }
                });
                self.next_due = next_due_for(&self.config, self.config.refresh_interval);
                (self.events)(RefreshSchedulerEvent::SettingsReloaded);
            }
            Err(error) => {
                (self.events)(RefreshSchedulerEvent::Error(format!(
                    "scheduler reload failed: {error}"
                )));
            }
        }
    }

    fn start_refresh_all(&mut self) {
        let account_ids = self
            .config
            .accounts
            .iter()
            .map(|account| account.id)
            .collect::<Vec<_>>();
        for account_id in account_ids {
            self.start_refresh(account_id);
        }
    }

    fn start_refresh(&mut self, account_id: Uuid) {
        if !self
            .config
            .accounts
            .iter()
            .any(|account| account.id == account_id && account.enabled)
        {
            debug!(%account_id, "refresh skipped for unknown or disabled account");
            return;
        }

        if self.refreshing.contains_key(&account_id) {
            debug!(%account_id, "refresh skipped because account is already refreshing");
            return;
        }

        (self.events)(RefreshSchedulerEvent::RefreshStarted(account_id));
        let executor = self.executor.clone();
        let sender = self.sender.clone();
        let task = tokio::spawn(async move {
            let query_state = match executor.refresh_account(account_id).await {
                Ok(query_state) => query_state,
                Err(error) => AccountQueryState::Failed {
                    error: error.to_string(),
                },
            };
            let _ = sender.send(RuntimeMessage::RefreshFinished {
                account_id,
                query_state,
            });
        });
        self.refreshing.insert(account_id, task.abort_handle());
    }

    fn start_connection_test(&mut self, draft: AccountDraft) {
        if self.connection_test_running {
            debug!("connection test skipped because one is already running");
            return;
        }
        self.connection_test_running = true;
        let executor = self.executor.clone();
        let sender = self.sender.clone();
        tokio::spawn(async move {
            let result = executor
                .test_account_connection(draft)
                .await
                .map_err(|error| error.to_string());
            let _ = sender.send(RuntimeMessage::ConnectionTestFinished(result));
        });
    }
}

fn next_due_for(config: &RefreshScheduleConfig, delay: Duration) -> Option<Instant> {
    if config.auto_refresh_enabled && !config.accounts.is_empty() {
        Some(Instant::now() + delay)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use tokio::time::{Duration, advance};

    use super::*;
    use crate::domain::ProviderKind;

    #[tokio::test(start_paused = true)]
    async fn automatic_refresh_runs_when_due() {
        let account_id = Uuid::new_v4();
        let executor = Arc::new(FakeExecutor::new(vec![account(account_id)]));
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor.clone(), events.handler(), sender, receiver);

        runtime.handle_auto_refresh_due();
        advance(Duration::from_millis(1)).await;
        drain_finished(&mut runtime).await;

        assert_eq!(executor.refresh_count(account_id), 1);
        assert!(events.contains_started(account_id));
        assert!(events.contains_finished(account_id));
    }

    #[tokio::test(start_paused = true)]
    async fn manual_refresh_uses_account_deduplication() {
        let account_id = Uuid::new_v4();
        let executor = Arc::new(FakeExecutor::new(vec![account(account_id)]).with_pending(true));
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor.clone(), events.handler(), sender, receiver);

        runtime.start_refresh(account_id);
        runtime.start_refresh(account_id);
        advance(Duration::from_millis(1)).await;

        assert_eq!(executor.refresh_count(account_id), 1);
        assert_eq!(runtime.refreshing.len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn pause_and_resume_control_next_deadline() {
        let account_id = Uuid::new_v4();
        let executor = Arc::new(FakeExecutor::new(vec![account(account_id)]));
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor, events.handler(), sender, receiver);

        assert!(runtime.next_due.is_some());
        assert!(!runtime.handle_command(SchedulerCommand::Pause));
        assert!(runtime.paused);
        assert!(runtime.next_due.is_none());
        assert!(!runtime.handle_command(SchedulerCommand::Resume));
        assert!(!runtime.paused);
        assert!(runtime.next_due.is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn reload_settings_replaces_accounts_and_schedule() {
        let first = Uuid::new_v4();
        let second = Uuid::new_v4();
        let executor = Arc::new(FakeExecutor::new(vec![account(first)]));
        executor.replace_accounts(vec![account(second)]);
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor, events.handler(), sender, receiver);

        runtime.reload_settings();

        assert_eq!(runtime.config.accounts[0].id, second);
        assert!(events.contains_settings_reloaded());
    }

    #[tokio::test(start_paused = true)]
    async fn reload_aborts_refresh_for_removed_account() {
        let account_id = Uuid::new_v4();
        let executor = Arc::new(FakeExecutor::new(vec![account(account_id)]).with_pending(true));
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor.clone(), events.handler(), sender, receiver);
        runtime.start_refresh(account_id);
        assert!(runtime.refreshing.contains_key(&account_id));

        executor.replace_accounts(Vec::new());
        runtime.reload_settings();

        assert!(!runtime.refreshing.contains_key(&account_id));
        assert!(runtime.config.accounts.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn failed_refresh_preserves_cached_state_from_executor() {
        let account_id = Uuid::new_v4();
        let stale = AccountQueryState::Stale {
            snapshot: snapshot(account_id),
            last_error: "network failed".to_string(),
        };
        let executor = Arc::new(FakeExecutor::new(vec![account(account_id)]).with_result(stale));
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor, events.handler(), sender, receiver);

        runtime.start_refresh(account_id);
        advance(Duration::from_millis(1)).await;
        drain_finished(&mut runtime).await;

        assert!(events.finished_state(account_id, |state| {
            matches!(state, AccountQueryState::Stale { .. })
        }));
    }

    #[tokio::test(start_paused = true)]
    async fn successful_refresh_finishes_and_allows_future_refresh() {
        let account_id = Uuid::new_v4();
        let executor = Arc::new(FakeExecutor::new(vec![account(account_id)]));
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor, events.handler(), sender, receiver);

        runtime.start_refresh(account_id);
        advance(Duration::from_millis(1)).await;
        drain_finished(&mut runtime).await;

        assert!(!runtime.refreshing.contains_key(&account_id));
        assert!(events.contains_finished(account_id));
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_command_stops_runtime_loop() {
        let account_id = Uuid::new_v4();
        let executor = Arc::new(FakeExecutor::new(vec![account(account_id)]));
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor, events.handler(), sender, receiver);

        assert!(runtime.handle_command(SchedulerCommand::Shutdown));
    }

    #[tokio::test(start_paused = true)]
    async fn settings_and_startup_commands_run_through_scheduler_runtime() {
        let executor = Arc::new(FakeExecutor::new(Vec::new()));
        let events = CapturedEvents::default();
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut runtime = runtime(executor.clone(), events.handler(), sender, receiver);

        assert!(!runtime.handle_command(SchedulerCommand::SaveSettings(settings_update())));
        assert!(!runtime.handle_command(SchedulerCommand::SetStartWithWindows(true)));

        assert_eq!(executor.settings_save_count(), 1);
        assert_eq!(executor.startup_changes(), vec![true]);
        assert!(events.contains_settings_save_finished());
        assert!(events.contains_startup_change_finished());
    }

    #[test]
    fn scheduler_command_debug_redacts_query_urls() {
        let query_url = "https://example.test/traffic?token=top-secret";

        let test_debug = format!(
            "{:?}",
            SchedulerCommand::TestConnection(AccountDraft {
                query_url: query_url.to_string(),
                ..AccountDraft::default()
            })
        );
        let mut update = settings_update();
        update.just_my_socks_query_url = query_url.to_string();
        let save_debug = format!("{:?}", SchedulerCommand::SaveSettings(update));

        assert!(!test_debug.contains(query_url));
        assert!(!save_debug.contains(query_url));
        assert!(test_debug.contains("<redacted>"));
        assert!(save_debug.contains("<redacted>"));
    }

    fn runtime(
        executor: Arc<FakeExecutor>,
        events: RefreshSchedulerEventHandler,
        sender: mpsc::UnboundedSender<RuntimeMessage>,
        receiver: mpsc::UnboundedReceiver<RuntimeMessage>,
    ) -> SchedulerRuntime {
        let config = executor.refresh_schedule_config().expect("config");
        SchedulerRuntime {
            executor,
            events,
            sender,
            receiver,
            next_due: next_due_for(&config, Duration::from_millis(10)),
            config,
            refreshing: HashMap::new(),
            connection_test_running: false,
            paused: false,
            startup_delay: Duration::from_millis(10),
        }
    }

    async fn drain_finished(runtime: &mut SchedulerRuntime) {
        while let Ok(message) = runtime.receiver.try_recv() {
            let should_shutdown = runtime.handle_runtime_message(message).await;
            assert!(!should_shutdown);
        }
    }

    fn account(id: Uuid) -> SubscriptionAccount {
        SubscriptionAccount {
            id,
            name: "Test".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: "test".to_string(),
            refresh_interval_minutes: None,
        }
    }

    fn settings_update() -> SettingsUpdate {
        SettingsUpdate {
            account_name: "Test".to_string(),
            just_my_socks_query_url: String::new(),
            auto_refresh_enabled: true,
            refresh_interval_minutes: 60,
            request_timeout_seconds: 15,
            traffic_unit: crate::domain::TrafficUnit::Decimal,
            start_with_windows: false,
            start_minimized: true,
            close_to_tray: true,
            theme_index: 0,
            notifications_enabled: true,
            low_remaining_percent: 20,
            notify_after_consecutive_failures: 3,
        }
    }

    fn snapshot(account_id: Uuid) -> crate::domain::TrafficSnapshot {
        crate::domain::TrafficSnapshot {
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
            source: crate::domain::SnapshotSource::Network,
        }
    }

    struct FakeExecutor {
        accounts: Mutex<Vec<SubscriptionAccount>>,
        counts: Mutex<HashMap<Uuid, usize>>,
        result: Mutex<Option<AccountQueryState>>,
        settings_save_count: Mutex<usize>,
        startup_changes: Mutex<Vec<bool>>,
        pending: bool,
    }

    impl FakeExecutor {
        fn new(accounts: Vec<SubscriptionAccount>) -> Self {
            Self {
                accounts: Mutex::new(accounts),
                counts: Mutex::new(HashMap::new()),
                result: Mutex::new(None),
                settings_save_count: Mutex::new(0),
                startup_changes: Mutex::new(Vec::new()),
                pending: false,
            }
        }

        fn with_result(self, result: AccountQueryState) -> Self {
            *self.result.lock().expect("result lock") = Some(result);
            self
        }

        fn with_pending(mut self, pending: bool) -> Self {
            self.pending = pending;
            self
        }

        fn replace_accounts(&self, accounts: Vec<SubscriptionAccount>) {
            *self.accounts.lock().expect("accounts lock") = accounts;
        }

        fn refresh_count(&self, account_id: Uuid) -> usize {
            self.counts
                .lock()
                .expect("counts lock")
                .get(&account_id)
                .copied()
                .unwrap_or(0)
        }

        fn settings_save_count(&self) -> usize {
            *self
                .settings_save_count
                .lock()
                .expect("settings save count lock")
        }

        fn startup_changes(&self) -> Vec<bool> {
            self.startup_changes
                .lock()
                .expect("startup changes lock")
                .clone()
        }
    }

    #[async_trait]
    impl RefreshExecutor for FakeExecutor {
        fn refresh_schedule_config(&self) -> Result<RefreshScheduleConfig, ServiceError> {
            Ok(RefreshScheduleConfig {
                accounts: self.accounts.lock().expect("accounts lock").clone(),
                auto_refresh_enabled: true,
                refresh_interval: Duration::from_secs(60),
            })
        }

        async fn refresh_account(
            &self,
            account_id: Uuid,
        ) -> Result<AccountQueryState, ServiceError> {
            *self
                .counts
                .lock()
                .expect("counts lock")
                .entry(account_id)
                .or_insert(0) += 1;

            if self.pending {
                std::future::pending::<()>().await;
            }

            Ok(self
                .result
                .lock()
                .expect("result lock")
                .clone()
                .unwrap_or(AccountQueryState::Available(snapshot(account_id))))
        }

        async fn test_account_connection(
            &self,
            _draft: AccountDraft,
        ) -> Result<ConnectionTestResult, ServiceError> {
            Ok(ConnectionTestResult {
                total_bytes: 100,
                used_bytes: 25,
                remaining_bytes: 75,
            })
        }

        fn save_account(&self, _draft: AccountDraft) -> Result<AppState, ServiceError> {
            Err(unconfigured_error("account save"))
        }

        fn delete_account(&self, _account_id: Uuid) -> Result<AppState, ServiceError> {
            Err(unconfigured_error("account delete"))
        }

        fn set_account_enabled(
            &self,
            _account_id: Uuid,
            _enabled: bool,
        ) -> Result<AppState, ServiceError> {
            Err(unconfigured_error("account enabled change"))
        }

        fn save_settings(&self, _update: SettingsUpdate) -> Result<AppState, ServiceError> {
            *self
                .settings_save_count
                .lock()
                .expect("settings save count lock") += 1;
            Err(ServiceError::Config(
                crate::infrastructure::config_store::ConfigError::Migration(
                    "settings save is not configured for this test".to_string(),
                ),
            ))
        }

        fn set_start_with_windows(&self, enabled: bool) -> Result<AppState, ServiceError> {
            self.startup_changes
                .lock()
                .expect("startup changes lock")
                .push(enabled);
            Err(ServiceError::Config(
                crate::infrastructure::config_store::ConfigError::Migration(
                    "startup change is not configured for this test".to_string(),
                ),
            ))
        }
    }

    fn unconfigured_error(operation: &str) -> ServiceError {
        ServiceError::Config(crate::infrastructure::config_store::ConfigError::Migration(
            format!("{operation} is not configured for this test"),
        ))
    }

    #[derive(Default)]
    struct CapturedEvents {
        events: Arc<Mutex<Vec<RefreshSchedulerEvent>>>,
    }

    impl CapturedEvents {
        fn handler(&self) -> RefreshSchedulerEventHandler {
            let events = self.events.clone();
            Arc::new(move |event| {
                events.lock().expect("events lock").push(event);
            })
        }

        fn contains_settings_reloaded(&self) -> bool {
            self.events
                .lock()
                .expect("events lock")
                .iter()
                .any(|event| matches!(event, RefreshSchedulerEvent::SettingsReloaded))
        }

        fn contains_settings_save_finished(&self) -> bool {
            self.events
                .lock()
                .expect("events lock")
                .iter()
                .any(|event| matches!(event, RefreshSchedulerEvent::SettingsSaveFinished(Err(_))))
        }

        fn contains_startup_change_finished(&self) -> bool {
            self.events
                .lock()
                .expect("events lock")
                .iter()
                .any(|event| matches!(event, RefreshSchedulerEvent::StartupChangeFinished(Err(_))))
        }

        fn contains_started(&self, account_id: Uuid) -> bool {
            self.events
                .lock()
                .expect("events lock")
                .iter()
                .any(|event| matches!(event, RefreshSchedulerEvent::RefreshStarted(event_account_id) if *event_account_id == account_id))
        }

        fn contains_finished(&self, account_id: Uuid) -> bool {
            self.finished_state(account_id, |_| true)
        }

        fn finished_state(
            &self,
            account_id: Uuid,
            predicate: impl Fn(&AccountQueryState) -> bool,
        ) -> bool {
            self.events
                .lock()
                .expect("events lock")
                .iter()
                .any(|event| match event {
                    RefreshSchedulerEvent::RefreshFinished {
                        account_id: event_account_id,
                        query_state,
                    } => *event_account_id == account_id && predicate(query_state),
                    _ => false,
                })
        }
    }
}
