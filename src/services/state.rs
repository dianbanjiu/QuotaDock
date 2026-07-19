use std::fmt;

use crate::domain::{
    AccountQueryState, GeneralSettings, NotificationSettings, SubscriptionAccount,
};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct AccountState {
    pub account: SubscriptionAccount,
    pub query: AccountQueryState,
    pub is_refreshing: bool,
}

#[derive(Clone)]
pub struct AppState {
    pub accounts: Vec<AccountState>,
    pub selected_account_id: Option<Uuid>,
    pub general_settings: GeneralSettings,
    pub notification_settings: NotificationSettings,
    pub status_message: String,
    pub auto_refresh_paused: bool,
}

impl AppState {
    pub fn selected_account(&self) -> Option<&AccountState> {
        let selected_id = self.selected_account_id?;
        self.accounts
            .iter()
            .find(|account| account.account.id == selected_id)
    }
}

impl fmt::Debug for AppState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppState")
            .field("accounts", &self.accounts)
            .field("selected_account_id", &self.selected_account_id)
            .field("general_settings", &self.general_settings)
            .field("notification_settings", &self.notification_settings)
            .field("status_message", &self.status_message)
            .field("auto_refresh_paused", &self.auto_refresh_paused)
            .finish()
    }
}
