use std::fmt;

use crate::domain::{
    AccountQueryState, GeneralSettings, NotificationSettings, SubscriptionAccount,
};

#[derive(Clone)]
pub struct AppState {
    pub account: AccountQueryState,
    pub selected_account: Option<SubscriptionAccount>,
    pub general_settings: GeneralSettings,
    pub notification_settings: NotificationSettings,
    pub settings: SettingsViewState,
    pub status_message: String,
    pub auto_refresh_paused: bool,
    pub is_refreshing: bool,
}

impl fmt::Debug for AppState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppState")
            .field("account", &self.account)
            .field("selected_account", &self.selected_account)
            .field("general_settings", &self.general_settings)
            .field("notification_settings", &self.notification_settings)
            .field("settings", &self.settings)
            .field("status_message", &self.status_message)
            .field("auto_refresh_paused", &self.auto_refresh_paused)
            .field("is_refreshing", &self.is_refreshing)
            .finish()
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct SettingsViewState {
    pub account_name: String,
    pub just_my_socks_query_url: String,
    pub query_url_revealed: bool,
}

impl fmt::Debug for SettingsViewState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SettingsViewState")
            .field("account_name", &self.account_name)
            .field("just_my_socks_query_url", &"<redacted>")
            .field("query_url_revealed", &self.query_url_revealed)
            .finish()
    }
}
