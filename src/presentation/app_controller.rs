use std::sync::{Arc, Mutex};

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::app::{AccountCardData, AppTray, MainWindow};
use crate::domain::{AccountQueryState, TrafficUnit};
use crate::presentation::state::{AccountStatusKind, TrayIconStatus};
use crate::presentation::ui_mapper::{account_card_view_model, tray_view_state};
use crate::services::refresh_scheduler::{
    RefreshExecutor, RefreshScheduler, RefreshSchedulerEvent, RefreshSchedulerOptions,
};
use crate::services::{AppState, ApplicationService, SettingsUpdate};

#[derive(Clone)]
pub struct AppController {
    inner: Arc<AppControllerInner>,
}

struct AppControllerInner {
    ui: slint::Weak<MainWindow>,
    tray: slint::Weak<AppTray>,
    state: Mutex<AppState>,
    scheduler: RefreshScheduler,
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
            .and_then(|state| state.selected_account.as_ref().map(|account| account.id));

        match account_id {
            Some(account_id) => self.inner.scheduler.refresh_now(account_id),
            None => self.set_status_message("Save an account before refreshing".to_string()),
        }
    }

    pub fn refresh_account(&self, account_id: &str) {
        let Ok(account_id) = account_id.parse::<uuid::Uuid>() else {
            self.set_status_message("Unable to refresh the selected account".to_string());
            return;
        };
        let is_known_account = self
            .inner
            .state
            .lock()
            .map(|state| {
                state
                    .selected_account
                    .as_ref()
                    .is_some_and(|account| account.id == account_id)
            })
            .unwrap_or(false);
        if !is_known_account {
            self.set_status_message("Unable to refresh the selected account".to_string());
            return;
        }

        self.inner.scheduler.refresh_now(account_id);
    }

    pub fn show_add_account_entry(&self) {
        self.set_status_message("Account editor will open here".to_string());
    }

    pub fn show_account_details(&self, account_id: &str) {
        let account_matches = account_id.parse::<uuid::Uuid>().ok().is_some_and(|id| {
            self.inner
                .state
                .lock()
                .map(|state| {
                    state
                        .selected_account
                        .as_ref()
                        .is_some_and(|account| account.id == id)
                })
                .unwrap_or(false)
        });
        if !account_matches {
            self.set_status_message("Unable to open the selected account".to_string());
            return;
        }

        if let Some(window) = self.inner.ui.upgrade() {
            window.set_current_page(2);
            show_window(&window);
        }
    }

    pub fn show_edit_account_entry(&self, account_id: &str) {
        let is_known_account = self
            .inner
            .state
            .lock()
            .map(|state| {
                state
                    .selected_account
                    .as_ref()
                    .is_some_and(|account| account.id.to_string() == account_id)
            })
            .unwrap_or(false);
        if is_known_account {
            self.set_status_message("Account editor will open here".to_string());
        } else {
            self.set_status_message("Unable to edit the selected account".to_string());
        }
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
        self.inner.scheduler.refresh_all();
    }

    pub fn show_overview(&self) {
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
            self.set_status_message("Automatic refresh is disabled in settings".to_string());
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

        self.set_status_message("Updating startup setting...".to_string());
        self.inner.scheduler.set_start_with_windows(enabled);
    }

    pub fn save_settings_from_ui(&self) {
        let Some(window) = self.inner.ui.upgrade() else {
            return;
        };

        let update = SettingsUpdate {
            account_name: window.get_settings_account_name().to_string(),
            just_my_socks_query_url: window.get_settings_query_url().to_string(),
            auto_refresh_enabled: window.get_settings_auto_refresh_enabled(),
            refresh_interval_minutes: parse_u32(&window.get_settings_refresh_interval(), 60),
            request_timeout_seconds: parse_u32(&window.get_settings_request_timeout(), 15),
            traffic_unit: if window.get_settings_traffic_unit_index() == 1 {
                TrafficUnit::Binary
            } else {
                TrafficUnit::Decimal
            },
            start_with_windows: window.get_settings_start_with_windows(),
            start_minimized: window.get_settings_start_minimized(),
            close_to_tray: window.get_settings_close_to_tray(),
            theme_index: window.get_settings_theme_index(),
            notifications_enabled: window.get_settings_notifications_enabled(),
            low_remaining_percent: parse_u8(&window.get_settings_low_threshold(), 20),
            notify_after_consecutive_failures: parse_u32(
                &window.get_settings_failure_threshold(),
                3,
            ),
        };

        self.set_status_message("Saving settings...".to_string());
        self.inner.scheduler.save_settings(update);
    }

    pub fn test_connection_from_ui(&self) {
        let Some(window) = self.inner.ui.upgrade() else {
            return;
        };
        let query_url = window.get_settings_query_url().to_string();
        if query_url.trim().is_empty() {
            self.set_status_message("Enter a Just My Socks query URL first".to_string());
            return;
        }

        self.set_status_message("Testing connection...".to_string());
        self.inner.scheduler.test_connection(query_url);
    }

    pub fn toggle_query_url_revealed(&self) {
        let Some(window) = self.inner.ui.upgrade() else {
            return;
        };
        window.set_settings_query_url_revealed(!window.get_settings_query_url_revealed());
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
}

fn handle_scheduler_event(inner: &Arc<AppControllerInner>, event: RefreshSchedulerEvent) {
    match event {
        RefreshSchedulerEvent::RefreshStarted(account_id) => {
            if selected_account_matches(inner, account_id) {
                set_account_refreshing_inner(inner, true, "Refreshing...".to_string());
            }
        }
        RefreshSchedulerEvent::RefreshFinished {
            account_id,
            query_state,
        } => {
            if selected_account_matches(inner, account_id) {
                replace_account_state_inner(inner, query_state, "Refresh finished".to_string());
            }
        }
        RefreshSchedulerEvent::SettingsReloaded => {
            set_status_message_inner(inner, "Refresh schedule updated".to_string());
        }
        RefreshSchedulerEvent::Paused => {
            set_refresh_pause_state_inner(inner, true, "Automatic refresh paused".to_string());
        }
        RefreshSchedulerEvent::Resumed => {
            set_refresh_pause_state_inner(inner, false, "Automatic refresh resumed".to_string());
        }
        RefreshSchedulerEvent::ConnectionTestFinished(Ok(())) => {
            set_status_message_inner(inner, "Connection test succeeded".to_string());
        }
        RefreshSchedulerEvent::ConnectionTestFinished(Err(error)) => {
            set_status_message_inner(inner, format!("Connection test failed: {error}"));
        }
        RefreshSchedulerEvent::SettingsSaveFinished(Ok(mut state)) => {
            state.status_message = "Settings saved".to_string();
            replace_state_inner(inner, state);
        }
        RefreshSchedulerEvent::SettingsSaveFinished(Err(error)) => {
            set_status_message_inner(inner, format!("Settings save failed: {error}"));
        }
        RefreshSchedulerEvent::StartupChangeFinished(Ok(mut state)) => {
            state.status_message = if state.general_settings.start_with_windows {
                "Start with Windows enabled".to_string()
            } else {
                "Start with Windows disabled".to_string()
            };
            replace_state_inner(inner, state);
        }
        RefreshSchedulerEvent::StartupChangeFinished(Err(error)) => {
            set_status_message_inner(inner, format!("Startup setting failed: {error}"));
        }
        RefreshSchedulerEvent::Stopped => {}
        RefreshSchedulerEvent::Error(error) => {
            set_status_message_inner(inner, error);
        }
    }
}

fn selected_account_matches(inner: &AppControllerInner, account_id: uuid::Uuid) -> bool {
    inner
        .state
        .lock()
        .ok()
        .and_then(|state| state.selected_account.as_ref().map(|account| account.id))
        == Some(account_id)
}

fn replace_account_state_inner(
    inner: &AppControllerInner,
    query_state: AccountQueryState,
    status_message: String,
) {
    let Ok(mut state) = inner.state.lock() else {
        return;
    };
    state.account = query_state;
    state.is_refreshing = false;
    state.status_message = status_message;
    invoke_state_sync(inner, state.clone());
}

fn set_account_refreshing_inner(
    inner: &AppControllerInner,
    is_refreshing: bool,
    status_message: String,
) {
    let Ok(mut state) = inner.state.lock() else {
        return;
    };
    state.is_refreshing = is_refreshing;
    state.status_message = status_message;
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
    let result = slint::invoke_from_event_loop(move || {
        if let Some(window) = ui.upgrade() {
            apply_state_to_window(&window, &state);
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

fn apply_state_to_window(window: &MainWindow, state: &AppState) {
    let card = state.selected_account.as_ref().map(|account| {
        let view = account_card_view_model(
            account,
            &state.account,
            state.general_settings.traffic_unit,
            state.is_refreshing,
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
            estimated_reset_text: view.estimated_reset_text.into(),
            last_updated_text: view.last_updated_text.into(),
            recent_error_text: view.recent_error_text.into(),
            is_refreshing: view.is_refreshing,
            has_snapshot: view.has_snapshot,
            has_valid_usage: view.has_valid_usage,
            is_over_quota: view.is_over_quota,
        }
    });
    let cards = card.clone().into_iter().collect::<Vec<_>>();
    window.set_overview_accounts(ModelRc::new(VecModel::from(cards)));
    window.set_details_has_account(card.is_some());
    window.set_details_account(card.unwrap_or_default());

    window.set_settings_account_name(state.settings.account_name.clone().into());
    window.set_settings_query_url(state.settings.just_my_socks_query_url.clone().into());
    window.set_settings_query_url_revealed(state.settings.query_url_revealed);
    window.set_settings_query_url_mask(
        mask_query_url(&state.settings.just_my_socks_query_url).into(),
    );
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
    window.set_settings_theme_index(match state.general_settings.theme {
        crate::domain::ThemeMode::System => 0,
        crate::domain::ThemeMode::Light => 1,
        crate::domain::ThemeMode::Dark => 2,
    });
    window.set_settings_notifications_enabled(state.notification_settings.enabled);
    window.set_settings_low_threshold(
        state
            .notification_settings
            .low_remaining_percent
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
    window.set_status_message(state.status_message.clone().into());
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
    let view = tray_view_state(
        state.selected_account.as_ref(),
        &state.account,
        &state.general_settings,
        &state.notification_settings,
        state.auto_refresh_paused,
    );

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

fn show_window(window: &MainWindow) {
    if let Err(error) = window.show() {
        tracing::error!(?error, "failed to show main window");
    }
}

fn mask_query_url(query_url: &str) -> String {
    if query_url.trim().is_empty() {
        "No URL saved".to_string()
    } else {
        "********".to_string()
    }
}

fn parse_u32(value: &str, fallback: u32) -> u32 {
    value.trim().parse().unwrap_or(fallback)
}

fn parse_u8(value: &str, fallback: u8) -> u8 {
    value.trim().parse().unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_update_preserves_unsaved_settings_draft() {
        let window = MainWindow::new().expect("create test window");
        let query_url = "https://example.test/traffic?token=unsaved-secret";
        window.set_settings_query_url(query_url.into());
        window.set_settings_account_name("Unsaved account".into());

        apply_status_to_window(&window, "Connection test succeeded");

        assert_eq!(window.get_settings_query_url().as_str(), query_url);
        assert_eq!(
            window.get_settings_account_name().as_str(),
            "Unsaved account"
        );
        assert_eq!(
            window.get_status_message().as_str(),
            "Connection test succeeded"
        );
    }
}
