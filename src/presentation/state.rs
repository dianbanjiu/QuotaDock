#[derive(Debug, Clone, PartialEq)]
pub struct AccountViewState {
    pub account_name: String,
    pub provider_name: String,
    pub total_traffic: String,
    pub used_traffic: String,
    pub remaining_traffic: String,
    pub usage_ratio: String,
    pub remaining_ratio: String,
    pub estimated_reset_date: String,
    pub last_success_update: String,
    pub query_status: String,
    pub is_refreshing: bool,
    pub has_snapshot: bool,
    pub usage_ratio_value: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayIconStatus {
    Normal,
    Warning,
    Critical,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayViewState {
    pub account_title: String,
    pub remaining_title: String,
    pub reset_title: String,
    pub refresh_mode_title: String,
    pub startup_title: String,
    pub tooltip: String,
    pub icon_status: TrayIconStatus,
}
