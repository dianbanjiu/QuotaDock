use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::app::{AccountCardData, AppTray, MainWindow};
use crate::domain::{AccountQueryState, TrafficUnit};
use crate::i18n::{Key, Locale, prefixed_error, translate};
use crate::presentation::state::{AccountStatusKind, TrayIconStatus};
use crate::presentation::ui_mapper::{account_card_view_model, format_bytes, tray_view_state};
use crate::services::refresh_scheduler::{
    RefreshExecutor, RefreshScheduler, RefreshSchedulerEvent, RefreshSchedulerOptions,
};
use crate::services::{
    AccountDraft, AccountValidationError, AppState, ApplicationService, ConnectionTestResult,
    SettingsUpdate,
};

#[derive(Clone)]
pub struct AppController {
    inner: Arc<AppControllerInner>,
}

struct AppControllerInner {
    ui: slint::Weak<MainWindow>,
    tray: slint::Weak<AppTray>,
    state: Mutex<AppState>,
    global_refreshing: AtomicBool,
    service: Arc<ApplicationService>,
    scheduler: RefreshScheduler,
    pending_settings_state: Mutex<
        Option<(
            crate::domain::GeneralSettings,
            crate::domain::NotificationSettings,
        )>,
    >,
}

impl AppController {
    pub fn new(
        service: Arc<ApplicationService>,
        ui: slint::Weak<MainWindow>,
        tray: slint::Weak<AppTray>,
    ) -> Result<Self, crate::services::ServiceError> {
        let state = service.app_state()?;
        let executor: Arc<dyn RefreshExecutor> = service.clone();
        let ui_weak = ui.clone();
        let tray_weak = tray.clone();
        let inner = Arc::new_cyclic(|weak: &std::sync::Weak<AppControllerInner>| {
            let weak_for_events = weak.clone();
            let events = Arc::new(move |event| {
                if let Some(inner) = weak_for_events.upgrade() {
                    handle_scheduler_event(&inner, event);
                }
            });
            AppControllerInner {
                ui: ui_weak,
                tray: tray_weak,
                state: Mutex::new(state),
                global_refreshing: AtomicBool::new(false),
                service: service.clone(),
                pending_settings_state: Mutex::new(None),
                scheduler: RefreshScheduler::start(
                    executor,
                    events,
                    RefreshSchedulerOptions::default(),
                ),
            }
        });

        Ok(Self { inner })
    }

    pub fn initialize_ui(&self) {
        self.sync_current_state();
    }

    pub fn refresh_now(&self) {
        let account_id = self
            .inner
            .state
            .lock()
            .ok()
            .and_then(|state| state.selected_account_id);

        match account_id {
            Some(account_id) => self.inner.scheduler.refresh_now(account_id),
            None => self.set_status_message(self.text(Key::StatusSaveAccountFirst)),
        }
    }

    pub fn refresh_account(&self, account_id: &str) {
        let Ok(account_id) = account_id.parse::<uuid::Uuid>() else {
            self.set_status_message(self.text(Key::StatusInvalidSelectedAccount));
            return;
        };
        let is_known_account = self
            .inner
            .state
            .lock()
            .map(|state| {
                state
                    .accounts
                    .iter()
                    .any(|account| account.account.id == account_id)
            })
            .unwrap_or(false);
        if !is_known_account {
            self.set_status_message(self.text(Key::StatusInvalidSelectedAccount));
            return;
        }

        self.inner.scheduler.refresh_now(account_id);
    }

    pub fn show_add_account_entry(&self) {
        let Some(window) = self.inner.ui.upgrade() else {
            return;
        };
        apply_draft_to_editor(&window, &AccountDraft::default(), false);
        window.set_current_page(3);
        show_window(&window);
    }

    pub fn show_account_details(&self, account_id: &str) {
        let Some(account_id) = parse_known_account_id(&self.inner, account_id) else {
            self.set_status_message(self.text(Key::StatusInvalidSelectedAccount));
            return;
        };

        if let Ok(mut state) = self.inner.state.lock() {
            state.selected_account_id = Some(account_id);
            invoke_state_sync(&self.inner, state.clone());
        }

        if let Some(window) = self.inner.ui.upgrade() {
            window.set_current_page(2);
            show_window(&window);
        }
    }

    pub fn show_edit_account_entry(&self, account_id: &str) {
        let Some(account_id) = parse_known_account_id(&self.inner, account_id) else {
            self.set_status_message(self.text(Key::StatusInvalidSelectedAccount));
            return;
        };
        match self.inner.service.account_draft(account_id) {
            Ok(draft) => {
                let Some(window) = self.inner.ui.upgrade() else {
                    return;
                };
                apply_draft_to_editor(&window, &draft, true);
                window.set_current_page(3);
                show_window(&window);
            }
            Err(error) => {
                self.set_status_message(prefixed_error(
                    self.locale(),
                    Key::ErrorEditAccount,
                    &error.to_string(),
                ));
            }
        }
    }

    pub fn test_editor_connection(&self) {
        let Some(window) = self.inner.ui.upgrade() else {
            return;
        };
        if window.get_editor_is_testing() || window.get_editor_is_saving() {
            return;
        }
        let draft = editor_draft(&window);
        if let Err(error) = draft.clone().validate() {
            apply_editor_validation_error(&window, &error);
            return;
        }
        clear_editor_feedback(&window);
        window.set_editor_is_testing(true);
        window.set_editor_test_status(self.text(Key::StatusTestingConnection).into());
        self.inner.scheduler.test_account_connection(draft);
    }

    pub fn save_account_from_editor(&self) {
        let Some(window) = self.inner.ui.upgrade() else {
            return;
        };
        if window.get_editor_is_testing() || window.get_editor_is_saving() {
            return;
        }
        let draft = editor_draft(&window);
        if let Err(error) = draft.clone().validate() {
            apply_editor_validation_error(&window, &error);
            return;
        }
        clear_editor_feedback(&window);
        window.set_editor_is_saving(true);
        window.set_editor_test_status(self.text(Key::Saving).into());
        self.inner.scheduler.save_account(draft);
    }

    pub fn test_saved_account(&self, account_id: &str) {
        let Some(account_id) = parse_known_account_id(&self.inner, account_id) else {
            self.set_status_message(self.text(Key::StatusInvalidSelectedAccount));
            return;
        };
        match self.inner.service.account_draft(account_id) {
            Ok(draft) => {
                self.set_status_message(self.text(Key::StatusTestingConnection));
                self.inner.scheduler.test_account_connection(draft);
            }
            Err(error) => self.set_status_message(prefixed_error(
                self.locale(),
                Key::StatusConnectionFailed,
                &error.to_string(),
            )),
        }
    }

    pub fn delete_account(&self, account_id: &str) {
        let Some(account_id) = parse_known_account_id(&self.inner, account_id) else {
            self.set_status_message(self.text(Key::StatusInvalidSelectedAccount));
            return;
        };
        self.set_status_message(self.text(Key::StatusDeletingAccount));
        self.inner.scheduler.delete_account(account_id);
    }

    pub fn set_account_enabled(&self, account_id: &str, enabled: bool) {
        let Some(account_id) = parse_known_account_id(&self.inner, account_id) else {
            self.set_status_message(self.text(Key::StatusInvalidSelectedAccount));
            return;
        };
        self.set_status_message(self.text(Key::StatusUpdatingAccount));
        self.inner
            .scheduler
            .set_account_enabled(account_id, enabled);
    }

    pub fn shutdown(&self) {
        self.inner.scheduler.shutdown();
    }

    pub fn pause_refresh(&self) {
        self.inner.scheduler.pause();
    }

    pub fn resume_refresh(&self) {
        self.inner.scheduler.resume();
    }

    pub fn refresh_all(&self) {
        self.inner.global_refreshing.store(true, Ordering::Relaxed);
        self.sync_current_state();
        self.inner.scheduler.refresh_all();
    }

    pub fn show_overview(&self) {
        // Rebuild relative timestamps when the page is opened without introducing a timer.
        self.sync_current_state();
        if let Some(window) = self.inner.ui.upgrade() {
            window.set_current_page(0);
            show_window(&window);
        }
    }

    pub fn show_settings(&self) {
        if let Some(window) = self.inner.ui.upgrade() {
            window.set_current_page(1);
            show_window(&window);
        }
    }

    pub fn should_start_hidden(&self, background_arg: bool) -> bool {
        background_arg
            || self
                .inner
                .state
                .lock()
                .map(|state| state.general_settings.start_minimized)
                .unwrap_or(true)
    }

    pub fn should_close_to_tray(&self) -> bool {
        self.inner
            .state
            .lock()
            .map(|state| state.general_settings.close_to_tray)
            .unwrap_or(true)
    }

    pub fn toggle_auto_refresh_pause(&self) {
        let Ok(state) = self.inner.state.lock() else {
            return;
        };

        if !state.general_settings.auto_refresh_enabled {
            drop(state);
            self.set_status_message(self.text(Key::StatusAutoRefreshDisabled));
            return;
        }

        if state.auto_refresh_paused {
            drop(state);
            self.resume_refresh();
        } else {
            drop(state);
            self.pause_refresh();
        }
    }

    pub fn toggle_start_with_windows(&self) {
        let enabled = self
            .inner
            .state
            .lock()
            .map(|state| !state.general_settings.start_with_windows)
            .unwrap_or(false);

        self.set_status_message(self.text(Key::StatusUpdatingStartup));
        self.inner.scheduler.set_start_with_windows(enabled);
    }

    pub fn apply_settings_from_ui(&self) {
        let Some(window) = self.inner.ui.upgrade() else {
            return;
        };
        if window.get_settings_is_saving() {
            return;
        }
        let update = match settings_update_from_window(&window) {
            Ok(update) => update,
            Err(message) => {
                let state = self.inner.state.lock().ok().map(|state| state.clone());
                if let Some(state) = state {
                    apply_settings_to_window(&window, &state);
                }
                apply_settings_feedback_to_window(&window, false, &message);
                self.set_status_message(message);
                return;
            }
        };
        let previous = {
            let Ok(mut state) = self.inner.state.lock() else {
                return;
            };
            let previous = (
                state.general_settings.clone(),
                state.notification_settings.clone(),
            );
            apply_settings_update_to_state(&mut state, &update);
            state.status_message.clear();
            invoke_state_sync(&self.inner, state.clone());
            previous
        };
        if let Ok(mut pending) = self.inner.pending_settings_state.lock() {
            *pending = Some(previous);
        }
        apply_settings_feedback_to_window(&window, true, "");
        self.inner.scheduler.save_settings(update);
    }

    fn sync_current_state(&self) {
        let Ok(state) = self.inner.state.lock().map(|state| state.clone()) else {
            return;
        };
        invoke_state_sync(&self.inner, state);
    }

    fn set_status_message(&self, status_message: String) {
        set_status_message_inner(&self.inner, status_message);
    }

    fn locale(&self) -> Locale {
        self.inner
            .state
            .lock()
            .map(|state| state.general_settings.locale)
            .unwrap_or_default()
    }

    fn text(&self, key: Key) -> String {
        translate(self.locale(), key).to_string()
    }
}

fn handle_scheduler_event(inner: &Arc<AppControllerInner>, event: RefreshSchedulerEvent) {
    let locale = current_locale(inner);
    match event {
        RefreshSchedulerEvent::RefreshStarted(account_id) => {
            set_account_refreshing_inner(inner, account_id, true);
        }
        RefreshSchedulerEvent::RefreshFinished {
            account_id,
            query_state,
        } => {
            replace_account_state_inner(inner, account_id, query_state);
        }
        RefreshSchedulerEvent::SettingsReloaded => {
            set_status_message_inner(
                inner,
                translate(locale, Key::StatusScheduleUpdated).to_string(),
            );
        }
        RefreshSchedulerEvent::Paused => {
            set_refresh_pause_state_inner(
                inner,
                true,
                translate(locale, Key::StatusAutoRefreshPaused).to_string(),
            );
        }
        RefreshSchedulerEvent::Resumed => {
            set_refresh_pause_state_inner(
                inner,
                false,
                translate(locale, Key::StatusAutoRefreshResumed).to_string(),
            );
        }
        RefreshSchedulerEvent::ConnectionTestFinished(Ok(result)) => {
            finish_connection_test(inner, Ok(result));
        }
        RefreshSchedulerEvent::ConnectionTestFinished(Err(error)) => {
            finish_connection_test(inner, Err(error));
        }
        RefreshSchedulerEvent::AccountSaveFinished(Ok(mut state)) => {
            state.status_message = translate(locale, Key::StatusAccountSaved).to_string();
            replace_state_inner(inner, state);
            invoke_editor_finished(inner, true);
        }
        RefreshSchedulerEvent::AccountSaveFinished(Err(error)) => {
            invoke_editor_error(inner, prefixed_error(locale, Key::ErrorAccountSave, &error));
        }
        RefreshSchedulerEvent::AccountDeleteFinished(Ok(mut state)) => {
            state.status_message = translate(locale, Key::StatusAccountDeleted).to_string();
            replace_state_inner(inner, state);
            invoke_show_overview(inner);
        }
        RefreshSchedulerEvent::AccountDeleteFinished(Err(error)) => {
            set_status_message_inner(
                inner,
                prefixed_error(locale, Key::ErrorAccountDelete, &error),
            );
        }
        RefreshSchedulerEvent::AccountEnabledFinished(Ok(mut state)) => {
            state.status_message = translate(locale, Key::StatusAccountUpdated).to_string();
            replace_state_inner(inner, state);
        }
        RefreshSchedulerEvent::AccountEnabledFinished(Err(error)) => {
            set_status_message_inner(
                inner,
                prefixed_error(locale, Key::ErrorAccountUpdate, &error),
            );
        }
        RefreshSchedulerEvent::SettingsSaveFinished(Ok(mut state)) => {
            if let Ok(mut pending) = inner.pending_settings_state.lock() {
                *pending = None;
            }
            state.status_message.clear();
            replace_state_inner(inner, state);
            invoke_settings_feedback(inner, false, String::new());
        }
        RefreshSchedulerEvent::SettingsSaveFinished(Err(error)) => {
            let previous = inner
                .pending_settings_state
                .lock()
                .ok()
                .and_then(|mut pending| pending.take());
            let error_message = if let Some((general, notifications)) = previous {
                let message = prefixed_error(general.locale, Key::ErrorSettingsSave, &error);
                let state = inner.state.lock().ok().map(|mut state| {
                    state.general_settings = general;
                    state.notification_settings = notifications;
                    state.status_message = message.clone();
                    state.clone()
                });
                if let Some(state) = state {
                    invoke_state_sync(inner, state);
                }
                message
            } else {
                let message = prefixed_error(locale, Key::ErrorSettingsSave, &error);
                set_status_message_inner(inner, message.clone());
                message
            };
            invoke_settings_feedback(inner, false, error_message);
        }
        RefreshSchedulerEvent::StartupChangeFinished(Ok(mut state)) => {
            state.status_message = if state.general_settings.start_with_windows {
                format!(
                    "{}: {}",
                    translate(locale, Key::StartWithWindows),
                    translate(locale, Key::Enabled)
                )
            } else {
                format!(
                    "{}: {}",
                    translate(locale, Key::StartWithWindows),
                    translate(locale, Key::Disabled)
                )
            };
            replace_state_inner(inner, state);
        }
        RefreshSchedulerEvent::StartupChangeFinished(Err(error)) => {
            set_status_message_inner(
                inner,
                prefixed_error(locale, Key::ErrorStartupSetting, &error),
            );
        }
        RefreshSchedulerEvent::Stopped => {}
        RefreshSchedulerEvent::Error(error) => {
            set_status_message_inner(inner, prefixed_error(locale, Key::Failed, &error));
        }
    }
}

fn current_locale(inner: &AppControllerInner) -> Locale {
    inner
        .state
        .lock()
        .map(|state| state.general_settings.locale)
        .unwrap_or_default()
}

fn replace_account_state_inner(
    inner: &AppControllerInner,
    account_id: uuid::Uuid,
    query_state: AccountQueryState,
) {
    let Ok(mut state) = inner.state.lock() else {
        return;
    };
    let Some(account) = state
        .accounts
        .iter_mut()
        .find(|account| account.account.id == account_id)
    else {
        return;
    };
    account.query = query_state;
    account.is_refreshing = false;
    state.status_message.clear();
    if !state.accounts.iter().any(|account| account.is_refreshing) {
        inner.global_refreshing.store(false, Ordering::Relaxed);
    }
    invoke_state_sync(inner, state.clone());
}

fn set_account_refreshing_inner(
    inner: &AppControllerInner,
    account_id: uuid::Uuid,
    is_refreshing: bool,
) {
    let Ok(mut state) = inner.state.lock() else {
        return;
    };
    let Some(account) = state
        .accounts
        .iter_mut()
        .find(|account| account.account.id == account_id)
    else {
        return;
    };
    account.is_refreshing = is_refreshing;
    state.status_message.clear();
    invoke_state_sync(inner, state.clone());
}

fn replace_state_inner(inner: &AppControllerInner, state: AppState) {
    if let Ok(mut current) = inner.state.lock() {
        *current = state.clone();
    }
    invoke_state_sync(inner, state);
}

fn set_status_message_inner(inner: &AppControllerInner, status_message: String) {
    let Ok(mut state) = inner.state.lock() else {
        return;
    };
    state.status_message = status_message.clone();
    drop(state);
    invoke_status_sync(inner, status_message);
}

fn set_refresh_pause_state_inner(inner: &AppControllerInner, paused: bool, status_message: String) {
    let Ok(mut state) = inner.state.lock() else {
        return;
    };
    state.auto_refresh_paused = paused;
    state.status_message = status_message;
    invoke_state_sync(inner, state.clone());
}

fn invoke_state_sync(inner: &AppControllerInner, state: AppState) {
    let ui = inner.ui.clone();
    let tray = inner.tray.clone();
    let global_refreshing = inner.global_refreshing.load(Ordering::Relaxed);
    let result = slint::invoke_from_event_loop(move || {
        if let Some(window) = ui.upgrade() {
            apply_state_to_window(&window, &state, global_refreshing);
        }
        if let Some(tray) = tray.upgrade() {
            apply_state_to_tray(&tray, &state);
        }
    });

    if let Err(error) = result {
        tracing::error!(?error, "failed to queue UI state synchronization");
    }
}

fn invoke_status_sync(inner: &AppControllerInner, status_message: String) {
    let ui = inner.ui.clone();
    let result = slint::invoke_from_event_loop(move || {
        if let Some(window) = ui.upgrade() {
            apply_status_to_window(&window, &status_message);
        }
    });

    if let Err(error) = result {
        tracing::error!(?error, "failed to queue UI status synchronization");
    }
}

fn finish_connection_test(
    inner: &AppControllerInner,
    result: Result<ConnectionTestResult, String>,
) {
    let (unit, locale) = inner
        .state
        .lock()
        .map(|state| {
            (
                state.general_settings.traffic_unit,
                state.general_settings.locale,
            )
        })
        .unwrap_or((TrafficUnit::Decimal, Locale::default()));
    let ui = inner.ui.clone();
    let status_message = match &result {
        Ok(_) => translate(locale, Key::StatusConnectionSucceeded).to_string(),
        Err(error) => prefixed_error(locale, Key::StatusConnectionFailed, error),
    };
    if let Ok(mut state) = inner.state.lock() {
        state.status_message = status_message.clone();
    }
    if let Err(error) = slint::invoke_from_event_loop(move || {
        let Some(window) = ui.upgrade() else {
            return;
        };
        window.set_status_message(status_message.clone().into());
        if window.get_current_page() != 3 {
            return;
        }
        window.set_editor_is_testing(false);
        match result {
            Ok(result) => {
                window.set_editor_test_status(
                    translate(locale, Key::StatusConnectionSuccessful).into(),
                );
                window.set_editor_test_total(format_bytes(result.total_bytes, unit).into());
                window.set_editor_test_used(format_bytes(result.used_bytes, unit).into());
                window.set_editor_test_remaining(format_bytes(result.remaining_bytes, unit).into());
            }
            Err(error) => {
                window.set_editor_test_status(
                    prefixed_error(locale, Key::StatusConnectionFailed, &error).into(),
                );
            }
        }
    }) {
        tracing::error!(?error, "failed to queue connection test result");
    }
}

fn invoke_editor_finished(inner: &AppControllerInner, show_overview: bool) {
    let ui = inner.ui.clone();
    if let Err(error) = slint::invoke_from_event_loop(move || {
        if let Some(window) = ui.upgrade() {
            window.set_editor_is_saving(false);
            window.set_editor_has_unsaved_changes(false);
            if show_overview {
                window.set_current_page(0);
            }
        }
    }) {
        tracing::error!(?error, "failed to queue account editor completion");
    }
}

fn invoke_editor_error(inner: &AppControllerInner, message: String) {
    let ui = inner.ui.clone();
    if let Ok(mut state) = inner.state.lock() {
        state.status_message = message.clone();
    }
    if let Err(error) = slint::invoke_from_event_loop(move || {
        if let Some(window) = ui.upgrade() {
            window.set_editor_is_saving(false);
            window.set_editor_test_status(message.clone().into());
            window.set_status_message(message.into());
        }
    }) {
        tracing::error!(?error, "failed to queue account editor error");
    }
}

fn invoke_show_overview(inner: &AppControllerInner) {
    let ui = inner.ui.clone();
    if let Err(error) = slint::invoke_from_event_loop(move || {
        if let Some(window) = ui.upgrade() {
            window.set_current_page(0);
        }
    }) {
        tracing::error!(?error, "failed to queue overview navigation");
    }
}

fn invoke_settings_feedback(inner: &AppControllerInner, is_saving: bool, error_message: String) {
    let ui = inner.ui.clone();
    if let Err(error) = slint::invoke_from_event_loop(move || {
        if let Some(window) = ui.upgrade() {
            apply_settings_feedback_to_window(&window, is_saving, &error_message);
        }
    }) {
        tracing::error!(?error, "failed to queue settings persistence feedback");
    }
}

fn apply_settings_feedback_to_window(window: &MainWindow, is_saving: bool, error_message: &str) {
    window.set_settings_is_saving(is_saving);
    window.set_settings_error_message(error_message.into());
}

fn apply_state_to_window(window: &MainWindow, state: &AppState, global_refreshing: bool) {
    let cards = state
        .accounts
        .iter()
        .map(|account| {
            account_card_data(
                account,
                state.general_settings.traffic_unit,
                state.general_settings.locale,
            )
        })
        .collect::<Vec<_>>();
    window.set_toolbar_has_enabled_accounts(cards.iter().any(|card| card.enabled));
    window.set_toolbar_is_refreshing(global_refreshing);
    let detail = state.selected_account_id.and_then(|selected_id| {
        cards
            .iter()
            .find(|card| card.id.as_str() == selected_id.to_string())
            .cloned()
    });
    window.set_overview_accounts(ModelRc::new(VecModel::from(cards)));
    window.set_details_has_account(detail.is_some());
    window.set_details_account(detail.unwrap_or_default());

    apply_settings_to_window(window, state);
    window.set_status_message(state.status_message.clone().into());
}

fn apply_settings_to_window(window: &MainWindow, state: &AppState) {
    let locale_index = match state.general_settings.locale {
        Locale::ZhCn => 0,
        Locale::ZhTw => 1,
        Locale::En => 2,
    };
    window.set_settings_locale_index(locale_index);
    window
        .global::<crate::app::Strings>()
        .set_locale_index(locale_index);
    window.set_settings_auto_refresh_enabled(state.general_settings.auto_refresh_enabled);
    window.set_settings_refresh_interval(
        state
            .general_settings
            .refresh_interval_minutes
            .to_string()
            .into(),
    );
    window.set_settings_request_timeout(
        state
            .general_settings
            .request_timeout_seconds
            .to_string()
            .into(),
    );
    window.set_settings_traffic_unit_index(match state.general_settings.traffic_unit {
        TrafficUnit::Decimal => 0,
        TrafficUnit::Binary => 1,
    });
    window.set_settings_start_with_windows(state.general_settings.start_with_windows);
    window.set_settings_start_minimized(state.general_settings.start_minimized);
    window.set_settings_close_to_tray(state.general_settings.close_to_tray);
    let theme_index = match state.general_settings.theme {
        crate::domain::ThemeMode::System => 0,
        crate::domain::ThemeMode::Light => 1,
        crate::domain::ThemeMode::Dark => 2,
    };
    window.set_settings_theme_index(theme_index);
    window.global::<crate::app::Theme>().set_mode(theme_index);
    window.set_active_theme_mode(theme_index);
    window.set_settings_notifications_enabled(state.notification_settings.enabled);
    window.set_settings_low_threshold(
        state
            .notification_settings
            .low_remaining_percent
            .to_string()
            .into(),
    );
    window.set_settings_critical_threshold(
        state
            .notification_settings
            .critical_remaining_percent
            .to_string()
            .into(),
    );
    window.set_settings_failure_threshold(
        state
            .notification_settings
            .notify_after_consecutive_failures
            .to_string()
            .into(),
    );
}

fn account_card_data(
    account: &crate::services::AccountState,
    unit: TrafficUnit,
    locale: Locale,
) -> AccountCardData {
    let view = account_card_view_model(
        &account.account,
        &account.query,
        unit,
        account.is_refreshing,
        locale,
    );
    AccountCardData {
        id: view.id.into(),
        name: view.name.into(),
        provider_name: view.provider_name.into(),
        status_text: view.status_text.into(),
        status_kind: account_status_index(view.status_kind),
        remaining_text: view.remaining_text.into(),
        total_text: view.total_text.into(),
        used_text: view.used_text.into(),
        usage_percent_text: view.usage_percent_text.into(),
        remaining_percent_text: view.remaining_percent_text.into(),
        usage_ratio: view.usage_ratio,
        remaining_ratio: view.remaining_ratio,
        estimated_reset_text: view.estimated_reset_text.into(),
        last_updated_text: view.last_updated_text.into(),
        last_updated_full_text: view.last_updated_full_text.into(),
        recent_error_text: view.recent_error_text.into(),
        is_refreshing: view.is_refreshing,
        has_snapshot: view.has_snapshot,
        has_valid_usage: view.has_valid_usage,
        is_over_quota: view.is_over_quota,
        enabled: account.account.enabled,
    }
}

fn account_status_index(status: AccountStatusKind) -> i32 {
    match status {
        AccountStatusKind::Normal => 0,
        AccountStatusKind::Low => 1,
        AccountStatusKind::Critical => 2,
        AccountStatusKind::Exhausted => 3,
        AccountStatusKind::Loading => 4,
        AccountStatusKind::Stale => 5,
        AccountStatusKind::Failed => 6,
        AccountStatusKind::Unknown => 7,
    }
}

fn apply_status_to_window(window: &MainWindow, status_message: &str) {
    window.set_status_message(status_message.into());
}

fn apply_state_to_tray(tray: &AppTray, state: &AppState) {
    let selected = state.selected_account();
    let view = tray_view_state(
        selected.map(|account| &account.account),
        selected
            .map(|account| &account.query)
            .unwrap_or(&AccountQueryState::NeverFetched),
        &state.general_settings,
        &state.notification_settings,
        state.auto_refresh_paused,
        state.general_settings.locale,
    );

    tray.global::<crate::app::Strings>()
        .set_locale_index(match state.general_settings.locale {
            Locale::ZhCn => 0,
            Locale::ZhTw => 1,
            Locale::En => 2,
        });

    tray.set_tray_account_title(view.account_title.into());
    tray.set_tray_remaining_title(view.remaining_title.into());
    tray.set_tray_reset_title(view.reset_title.into());
    tray.set_tray_refresh_mode_title(view.refresh_mode_title.into());
    tray.set_tray_startup_title(view.startup_title.into());
    tray.set_tray_tooltip(view.tooltip.into());
    tray.set_tray_icon_status(match view.icon_status {
        TrayIconStatus::Normal => 0,
        TrayIconStatus::Warning => 1,
        TrayIconStatus::Critical => 2,
        TrayIconStatus::Error => 3,
    });
}

fn parse_known_account_id(inner: &AppControllerInner, value: &str) -> Option<uuid::Uuid> {
    let account_id = value.parse::<uuid::Uuid>().ok()?;
    inner.state.lock().ok().and_then(|state| {
        state
            .accounts
            .iter()
            .any(|account| account.account.id == account_id)
            .then_some(account_id)
    })
}

fn editor_draft(window: &MainWindow) -> AccountDraft {
    AccountDraft {
        account_id: if window.get_editor_account_id().is_empty() {
            None
        } else {
            window.get_editor_account_id().parse().ok()
        },
        provider: crate::domain::ProviderKind::JustMySocks,
        name: window.get_editor_account_name().to_string(),
        query_url: window.get_editor_query_url().to_string(),
        enabled: window.get_editor_enabled(),
    }
}

fn apply_draft_to_editor(window: &MainWindow, draft: &AccountDraft, is_editing: bool) {
    window.set_editor_mode(if is_editing { 1 } else { 0 });
    window.set_editor_account_id(
        draft
            .account_id
            .map(|value| value.to_string())
            .unwrap_or_default()
            .into(),
    );
    window.set_editor_provider_index(match draft.provider {
        crate::domain::ProviderKind::JustMySocks => 0,
    });
    window.set_editor_account_name(draft.name.clone().into());
    window.set_editor_query_url(draft.query_url.clone().into());
    window.set_editor_query_url_revealed(false);
    window.set_editor_enabled(draft.enabled);
    window.set_editor_is_testing(false);
    window.set_editor_is_saving(false);
    window.set_editor_has_unsaved_changes(false);
    clear_editor_feedback(window);
}

fn clear_editor_feedback(window: &MainWindow) {
    window.set_editor_name_error("".into());
    window.set_editor_query_url_error("".into());
    window.set_editor_test_status("".into());
    window.set_editor_test_total("".into());
    window.set_editor_test_used("".into());
    window.set_editor_test_remaining("".into());
}

fn apply_editor_validation_error(window: &MainWindow, error: &AccountValidationError) {
    clear_editor_feedback(window);
    let locale = locale_from_index(window.get_settings_locale_index());
    let message = match error {
        AccountValidationError::NameRequired => translate(locale, Key::ValidationNameRequired),
        AccountValidationError::NameTooLong => translate(locale, Key::ValidationNameTooLong),
        AccountValidationError::QueryUrlRequired => translate(locale, Key::ValidationUrlRequired),
        AccountValidationError::QueryUrlInvalid => translate(locale, Key::ValidationUrlInvalid),
        AccountValidationError::QueryUrlScheme => translate(locale, Key::ValidationUrlScheme),
    };
    match error {
        AccountValidationError::NameRequired | AccountValidationError::NameTooLong => {
            window.set_editor_name_error(message.into());
        }
        AccountValidationError::QueryUrlRequired
        | AccountValidationError::QueryUrlInvalid
        | AccountValidationError::QueryUrlScheme => {
            window.set_editor_query_url_error(message.into());
        }
    }
}

fn show_window(window: &MainWindow) {
    if let Err(error) = window.show() {
        tracing::error!(?error, "failed to show main window");
    }
}

fn settings_update_from_window(window: &MainWindow) -> Result<SettingsUpdate, String> {
    let locale = locale_from_index(window.get_settings_locale_index());
    let refresh_interval_minutes = parse_setting_number(
        &window.get_settings_refresh_interval(),
        locale,
        Key::RefreshInterval,
        1,
        10_080,
    )?;
    let request_timeout_seconds = parse_setting_number(
        &window.get_settings_request_timeout(),
        locale,
        Key::RequestTimeout,
        1,
        300,
    )?;
    let low_remaining_percent = parse_setting_number(
        &window.get_settings_low_threshold(),
        locale,
        Key::LowThreshold,
        0,
        100,
    )? as u8;
    let critical_remaining_percent = parse_setting_number(
        &window.get_settings_critical_threshold(),
        locale,
        Key::CriticalThreshold,
        0,
        100,
    )? as u8;
    if critical_remaining_percent > low_remaining_percent {
        return Err(translate(locale, Key::ErrorCriticalThreshold).to_string());
    }
    let notify_after_consecutive_failures = parse_setting_number(
        &window.get_settings_failure_threshold(),
        locale,
        Key::FailureThreshold,
        1,
        100,
    )?;

    Ok(SettingsUpdate {
        auto_refresh_enabled: window.get_settings_auto_refresh_enabled(),
        refresh_interval_minutes,
        request_timeout_seconds,
        traffic_unit: if window.get_settings_traffic_unit_index() == 1 {
            TrafficUnit::Binary
        } else {
            TrafficUnit::Decimal
        },
        start_with_windows: window.get_settings_start_with_windows(),
        start_minimized: window.get_settings_start_minimized(),
        close_to_tray: window.get_settings_close_to_tray(),
        theme_index: window.get_settings_theme_index(),
        locale,
        notifications_enabled: window.get_settings_notifications_enabled(),
        low_remaining_percent,
        critical_remaining_percent,
        notify_after_consecutive_failures,
    })
}

fn parse_setting_number(
    value: &str,
    locale: Locale,
    label: Key,
    minimum: u32,
    maximum: u32,
) -> Result<u32, String> {
    let parsed = value.trim().parse::<u32>().map_err(|_| {
        format!(
            "{} {}",
            translate(locale, label),
            translate(locale, Key::ErrorNumber)
        )
    })?;
    if !(minimum..=maximum).contains(&parsed) {
        return Err(format!(
            "{} {} {minimum}–{maximum}",
            translate(locale, label),
            translate(locale, Key::ErrorRange)
        ));
    }
    Ok(parsed)
}

fn apply_settings_update_to_state(state: &mut AppState, update: &SettingsUpdate) {
    state.general_settings.auto_refresh_enabled = update.auto_refresh_enabled;
    state.general_settings.refresh_interval_minutes = update.refresh_interval_minutes;
    state.general_settings.request_timeout_seconds = update.request_timeout_seconds;
    state.general_settings.traffic_unit = update.traffic_unit;
    state.general_settings.start_with_windows = update.start_with_windows;
    state.general_settings.start_minimized = update.start_minimized;
    state.general_settings.close_to_tray = update.close_to_tray;
    state.general_settings.theme = match update.theme_index {
        1 => crate::domain::ThemeMode::Light,
        2 => crate::domain::ThemeMode::Dark,
        _ => crate::domain::ThemeMode::System,
    };
    state.general_settings.locale = update.locale;
    state.notification_settings.enabled = update.notifications_enabled;
    state.notification_settings.low_remaining_percent = update.low_remaining_percent;
    state.notification_settings.critical_remaining_percent = update.critical_remaining_percent;
    state
        .notification_settings
        .notify_after_consecutive_failures = update.notify_after_consecutive_failures;
}

fn locale_from_index(index: i32) -> Locale {
    match index {
        1 => Locale::ZhTw,
        2 => Locale::En,
        _ => Locale::ZhCn,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ProviderKind;
    use slint::Model;

    #[test]
    fn ui_state_helpers_preserve_drafts_and_map_editor_feedback() {
        let window = MainWindow::new().expect("create test window");

        apply_status_to_window(&window, "Connection test succeeded");

        assert_eq!(
            window.get_status_message().as_str(),
            "Connection test succeeded"
        );
        apply_settings_feedback_to_window(&window, false, "Settings save failed");
        assert_eq!(
            window.get_settings_error_message().as_str(),
            "Settings save failed"
        );
        assert!(!window.get_settings_is_saving());
        apply_settings_feedback_to_window(&window, true, "");
        assert!(window.get_settings_is_saving());
        assert!(window.get_settings_error_message().is_empty());
        let account_id = uuid::Uuid::new_v4();
        let draft = AccountDraft {
            account_id: Some(account_id),
            provider: ProviderKind::JustMySocks,
            name: "Edited account".to_string(),
            query_url: "https://example.test/traffic?token=secret".to_string(),
            enabled: false,
        };

        apply_draft_to_editor(&window, &draft, true);
        let round_trip = editor_draft(&window);

        assert_eq!(round_trip, draft);
        assert_eq!(window.get_editor_mode(), 1);
        assert!(!window.get_editor_query_url_revealed());
        assert!(!window.get_editor_has_unsaved_changes());

        apply_editor_validation_error(&window, &AccountValidationError::NameRequired);
        assert!(!window.get_editor_name_error().is_empty());
        assert!(window.get_editor_query_url_error().is_empty());

        apply_editor_validation_error(&window, &AccountValidationError::QueryUrlScheme);
        assert!(window.get_editor_name_error().is_empty());
        assert!(!window.get_editor_query_url_error().is_empty());

        window.set_settings_refresh_interval("".into());
        let mut state = AppState {
            accounts: Vec::new(),
            selected_account_id: None,
            general_settings: crate::domain::GeneralSettings::default(),
            notification_settings: crate::domain::NotificationSettings::default(),
            status_message: String::new(),
            auto_refresh_paused: false,
        };
        assert!(settings_update_from_window(&window).is_err());
        assert_eq!(state.general_settings.refresh_interval_minutes, 60);
        window.set_settings_refresh_interval("120".into());
        window.set_settings_request_timeout("30".into());
        window.set_settings_low_threshold("20".into());
        window.set_settings_critical_threshold("10".into());
        window.set_settings_failure_threshold("4".into());
        window.set_settings_theme_index(2);
        window.set_settings_locale_index(2);
        window.set_settings_traffic_unit_index(1);
        window.set_settings_auto_refresh_enabled(false);
        let update = settings_update_from_window(&window).expect("valid settings");
        assert_eq!(update.refresh_interval_minutes, 120);
        assert_eq!(update.request_timeout_seconds, 30);
        assert_eq!(update.traffic_unit, TrafficUnit::Binary);
        assert_eq!(update.theme_index, 2);
        assert_eq!(update.locale, Locale::En);
        assert!(!update.auto_refresh_enabled);

        apply_settings_update_to_state(&mut state, &update);
        apply_settings_to_window(&window, &state);
        assert_eq!(state.general_settings.refresh_interval_minutes, 120);
        assert_eq!(state.general_settings.traffic_unit, TrafficUnit::Binary);
        assert_eq!(state.general_settings.theme, crate::domain::ThemeMode::Dark);
        assert!(!state.general_settings.auto_refresh_enabled);
        assert_eq!(window.global::<crate::app::Theme>().get_mode(), 2);

        state.general_settings.locale = Locale::ZhTw;
        apply_settings_to_window(&window, &state);
        assert_eq!(window.get_settings_locale_index(), 1);
        assert_eq!(
            window.global::<crate::app::Strings>().get_nav_overview(),
            "總覽"
        );

        apply_state_to_window(&window, &state, false);
        assert!(!window.get_toolbar_is_refreshing());
        apply_state_to_window(&window, &state, true);
        assert!(window.get_toolbar_is_refreshing());

        assert_ui_layout_matrix(&window);
    }

    #[test]
    fn declarative_ui_keeps_responsive_keyboard_and_scroll_contracts() {
        let app_window = include_str!("../../ui/app-window.slint");
        let app_button = include_str!("../../ui/components/app-button.slint");
        let app_switch = include_str!("../../ui/components/app-switch.slint");
        let navigation = include_str!("../../ui/components/navigation-tabs.slint");
        let toolbar = include_str!("../../ui/components/top-toolbar.slint");
        let account_item = include_str!("../../ui/components/account-list-item.slint");
        let icon_button = include_str!("../../ui/components/icon-button.slint");
        let tooltip_overlay = include_str!("../../ui/components/tooltip-overlay.slint");
        let progress = include_str!("../../ui/components/traffic-progress.slint");
        let overview = include_str!("../../ui/pages/overview-page.slint");
        let details = include_str!("../../ui/pages/account-details-page.slint");
        let editor = include_str!("../../ui/pages/account-editor-page.slint");
        let provider_form = include_str!("../../ui/components/provider-form.slint");
        let settings = include_str!("../../ui/pages/settings-page.slint");
        let settings_section = include_str!("../../ui/components/settings-section.slint");
        let setting_row = include_str!("../../ui/components/setting-row.slint");
        let status_pill = include_str!("../../ui/components/status-pill.slint");

        assert!(app_window.contains("min-width: 760px"));
        assert!(app_window.contains("TopToolbar"));
        assert!(!app_window.contains("SideNavigation"));
        assert!(navigation.contains("inherits FocusScope"));
        assert!(navigation.contains("focus-on-tab-navigation: true"));
        assert!(navigation.contains("Key.Return"));
        assert!(navigation.contains("Key.Space"));
        assert!(navigation.contains("accessible-role: button"));
        assert!(navigation.contains("root.current-page == 0 || root.current-page == 2"));
        assert!(toolbar.contains("refresh-all-requested"));
        assert!(toolbar.contains("add-account-requested"));
        assert!(
            toolbar.contains("show-global-actions: root.current-page == 0 && root.has-accounts")
        );
        assert_eq!(
            toolbar.matches("visible: root.show-global-actions").count(),
            2
        );
        assert_eq!(
            toolbar.matches("width: root.show-global-actions ?").count(),
            2
        );
        assert!(toolbar.contains("assets/icons/refresh-all.svg"));
        assert!(toolbar.contains("assets/icons/add.svg"));
        assert!(toolbar.contains("component ToolbarIcon"));
        assert!(toolbar.contains("width: Theme.toolbar-icon-size"));
        assert!(toolbar.contains("height: Theme.action-size"));
        assert!(toolbar.contains("spacing: Theme.spacing-sm"));
        assert!(account_item.contains("height: Theme.account-card-height"));
        assert!(account_item.contains("ProviderIcon"));
        assert!(account_item.contains("IconButton"));
        assert!(account_item.contains("min-width: 190px"));
        assert!(account_item.contains("preferred-width: 280px"));
        assert!(account_item.contains("horizontal-stretch: 2"));
        assert!(account_item.contains("root.data.name"));
        assert!(account_item.contains("horizontal-alignment: left"));
        assert!(account_item.contains("last-updated-full-text"));
        assert!(account_item.contains("root.data.remaining-text + \" / \" + root.data.total-text"));
        assert!(account_item.contains("font-size: Theme.font-size-body"));
        assert!(account_item.contains("font-weight: 400"));
        assert!(!account_item.contains("import { TrafficProgress"));
        assert!(!account_item.contains("root.data.usage-percent-text"));
        assert!(!account_item.contains("root.data.estimated-reset-text"));
        assert!(!account_item.contains("Strings.traffic-used"));
        assert!(account_item.contains("assets/icons/refresh.svg"));
        assert!(account_item.contains("assets/icons/edit.svg"));
        assert!(account_item.contains("assets/icons/more.svg"));
        assert!(!account_item.contains('↻'));
        assert!(!account_item.contains('✎'));
        assert!(!account_item.contains('⋯'));
        assert!(account_item.contains("actions-popup := PopupWindow"));
        assert!(account_item.contains("close-policy: close-on-click-outside"));
        assert!(account_item.contains("event.text == Key.Escape"));
        assert!(!account_item.contains("Strings.close"));
        assert!(!account_item.contains("actions-open"));
        assert!(icon_button.contains("in property <image> icon"));
        assert!(icon_button.contains("accessible-label: root.tooltip"));
        assert!(icon_button.contains("TooltipState.request-show"));
        assert!(toolbar.contains("TooltipState.request-show"));
        assert!(account_item.contains("TooltipState.request-show"));
        assert!(app_window.contains("TooltipOverlay"));
        assert!(tooltip_overlay.contains("export global TooltipState"));
        assert!(icon_button.contains("absolute-position"));
        assert!(toolbar.contains("absolute-position"));
        assert!(tooltip_overlay.contains("interval: 400ms"));
        assert!(tooltip_overlay.contains("TooltipState.pending = false"));
        assert!(!tooltip_overlay.contains("self.running = false"));
        assert_eq!(tooltip_overlay.matches("Timer {").count(), 1);
        assert!(progress.contains("x: 0px"));
        assert!(progress.contains("root.remaining-ratio > 1 ? 1"));
        assert!(!progress.contains("usage-ratio"));
        assert!(overview.contains("root.accounts.length * Theme.account-card-height"));
        assert!(overview.contains("ScrollBarPolicy.as-needed"));
        assert!(overview.contains("Theme.account-list-bottom-padding"));
        assert!(overview.contains("content-region := Rectangle"));
        assert!(!overview.contains("VerticalBox"));
        assert!(overview.contains("width: account-scroll.visible-width"));
        assert!(overview.contains("alignment: start"));
        assert!(!overview.contains("status-message"));
        assert!(!overview.contains("max(self.visible-height"));
        assert!(!overview.contains("visible-width - 14px"));
        assert!(overview.contains("width: min(parent.width, 520px)"));
        assert_eq!(overview.matches("vertical-stretch: 1").count(), 1);
        assert!(account_item.contains("root.width - self.width - Theme.card-padding"));
        assert!(details.contains("delete-requested(string, string)"));
        assert!(details.contains("TrafficHistoryPlaceholder"));
        assert!(details.contains("Theme.details-content-max-width"));
        assert!(details.contains("remaining-ratio: root.account.remaining-ratio"));
        assert!(details.contains("Strings.last-updated"));
        assert!(!details.contains("Strings.last-success"));
        assert!(!details.contains("DetailRow { label: Strings.status"));
        assert!(details.contains("assets/icons/refresh.svg"));
        assert!(details.contains("assets/icons/edit.svg"));
        assert!(editor.contains("test-requested"));
        assert!(editor.contains("save-requested"));
        assert!(editor.contains("delete-requested(string, string)"));
        assert!(editor.contains("Theme.editor-content-max-width"));
        assert!(editor.contains("form-layout.preferred-height"));
        assert!(editor.contains("editor-actions := Rectangle"));
        assert!(editor.contains("AppSwitch"));
        assert!(editor.contains("Strings.read-only"));
        assert!(editor.contains("height: root.test-status != \"\" ? 78px : 0px"));
        assert!(!editor.contains("ComboBox"));
        assert!(!editor.contains("? 128px"));
        assert_eq!(provider_form.matches("padding: 0px").count(), 2);
        assert!(provider_form.contains("min-height: Theme.control-height-md"));
        assert!(provider_form.contains("max-height: Theme.control-height-md"));
        assert!(settings.contains("SettingsSection"));
        assert!(settings.contains("Strings.settings-automatic"));
        assert!(settings.contains("error-message"));
        assert!(!settings.contains("status-message"));
        assert!(!settings.contains("VerticalBox"));
        assert_eq!(settings.matches("description:").count(), 3);
        assert_eq!(settings.matches("show-divider: false").count(), 4);
        for removed_description in [
            "auto-refresh-description",
            "request-timeout-description",
            "close-to-tray-description",
            "start-minimized-description",
            "theme-description",
            "traffic-unit-description",
            "language-description",
            "enable-notifications-description",
            "critical-threshold-description",
            "start-with-windows-description",
        ] {
            assert!(!settings.contains(removed_description));
        }
        assert!(!settings.contains("PageHeader"));
        assert!(settings_section.contains("@children"));
        assert!(settings_section.contains("Theme.settings-section-padding"));
        assert!(setting_row.contains("Switch"));
        assert!(setting_row.contains("AppSwitch"));
        assert!(setting_row.contains("ComboBox"));
        assert!(setting_row.contains("cross-axis-alignment: center"));
        assert!(setting_row.contains("Theme.setting-row-height"));
        assert!(setting_row.contains("Theme.control-height-md"));
        assert!(setting_row.contains("Theme.settings-number-width"));
        assert!(setting_row.contains("font-size: Theme.font-size-body"));
        assert!(app_button.contains("root.kind == 1"));
        assert!(app_button.contains("root.kind == 2"));
        assert!(app_button.contains("accessible-role: button"));
        assert!(app_switch.contains("accessible-role: switch"));
        assert!(app_switch.contains("accessible-checked <=> root.checked"));
        assert!(status_pill.contains("Theme.normal-foreground"));
        assert!(status_pill.contains("Theme.warning-foreground"));
        assert!(status_pill.contains("Theme.critical-foreground"));
        assert!(status_pill.contains("Theme.error-foreground"));
        assert!(status_pill.contains("Theme.stale-foreground"));
        assert!(app_window.contains("title: Strings.delete-account-title"));
        assert!(app_window.contains("root.delete-account-name"));
        for ui_source in [
            app_window,
            navigation,
            toolbar,
            account_item,
            icon_button,
            progress,
            overview,
            details,
            editor,
            settings,
            settings_section,
            setting_row,
        ] {
            assert!(!ui_source.contains("Timer"));
            assert!(!ui_source.contains("animation"));
        }
        for scrollable_page in [overview, details, editor, settings] {
            assert!(scrollable_page.contains("ScrollView"));
        }

        for icon in [
            &include_bytes!("../../assets/icons/refresh.svg")[..],
            &include_bytes!("../../assets/icons/edit.svg")[..],
            &include_bytes!("../../assets/icons/more.svg")[..],
            &include_bytes!("../../assets/icons/add.svg")[..],
            &include_bytes!("../../assets/icons/refresh-all.svg")[..],
        ] {
            assert!(icon.starts_with(b"<svg"));
            assert!(icon.len() > 100);
        }
    }

    #[test]
    fn semantic_status_foregrounds_meet_wcag_text_contrast() {
        let theme = include_str!("../../ui/theme/tokens.slint");
        let pairs = [
            ("#8ad8c6", "#213e38"),
            ("#25695b", "#e3f3ef"),
            ("#f1c874", "#49391f"),
            ("#815400", "#fff2d8"),
            ("#ffb197", "#4a2c23"),
            ("#963919", "#fbe9e2"),
            ("#ffb0b0", "#482829"),
            ("#982929", "#f9e5e5"),
            ("#d4c0f0", "#382f49"),
            ("#654990", "#eee8f8"),
        ];

        for (foreground, background) in pairs {
            assert!(theme.contains(foreground));
            assert!(theme.contains(background));
            assert!(
                contrast_ratio(foreground, background) >= 4.5,
                "{foreground} on {background} does not meet 4.5:1"
            );
        }
    }

    fn contrast_ratio(foreground: &str, background: &str) -> f64 {
        let foreground = relative_luminance(parse_hex_color(foreground));
        let background = relative_luminance(parse_hex_color(background));
        (foreground.max(background) + 0.05) / (foreground.min(background) + 0.05)
    }

    fn parse_hex_color(value: &str) -> [u8; 3] {
        let parse = |range| u8::from_str_radix(&value[range], 16).unwrap_or_default();
        [parse(1..3), parse(3..5), parse(5..7)]
    }

    fn relative_luminance(color: [u8; 3]) -> f64 {
        let linear = |channel: u8| {
            let channel = f64::from(channel) / 255.0;
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color[0]) + 0.7152 * linear(color[1]) + 0.0722 * linear(color[2])
    }

    fn assert_ui_layout_matrix(window: &MainWindow) {
        for (width, height) in [(760, 500), (950, 680), (1200, 760)] {
            window
                .window()
                .set_size(slint::PhysicalSize::new(width, height));
            let actual = window.window().size();
            assert_eq!(actual.width, width);
            assert_eq!(actual.height, height);
        }

        let strings = window.global::<crate::app::Strings>();
        for locale_index in 0..=2 {
            strings.set_locale_index(locale_index);
            assert!(!strings.get_nav_overview().is_empty());
            assert!(!strings.get_nav_settings().is_empty());
            assert!(!strings.get_refresh_all().is_empty());
            assert!(!strings.get_add_account().is_empty());
            assert!(!strings.get_settings_automatic().is_empty());
            assert!(!strings.get_account_count_singular().is_empty());
        }

        let theme = window.global::<crate::app::Theme>();
        theme.set_mode(1);
        assert!(!theme.get_dark());
        theme.set_mode(2);
        assert!(theme.get_dark());

        let sample = AccountCardData {
            id: uuid::Uuid::new_v4().to_string().into(),
            name: "Long account name for responsive layout".into(),
            provider_name: "Just My Socks".into(),
            status_text: "Available".into(),
            remaining_text: "74.28 GB".into(),
            total_text: "100.00 GB".into(),
            used_text: "25.72 GB".into(),
            usage_percent_text: "25.72%".into(),
            remaining_percent_text: "74.28%".into(),
            usage_ratio: 0.2572,
            remaining_ratio: 0.7428,
            estimated_reset_text: "2026-08-06 00:00".into(),
            last_updated_text: "3 minutes ago".into(),
            last_updated_full_text: "2026-07-19 12:00".into(),
            recent_error_text: "-".into(),
            has_snapshot: true,
            has_valid_usage: true,
            enabled: true,
            ..Default::default()
        };
        for account_count in [0, 1, 4] {
            window.set_overview_accounts(ModelRc::new(VecModel::from(vec![
                sample.clone();
                account_count
            ])));
            assert_eq!(window.get_overview_accounts().row_count(), account_count);
        }

        for page in 0..=3 {
            window.set_current_page(page);
            assert_eq!(window.get_current_page(), page);
        }
    }
}
