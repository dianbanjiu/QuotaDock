#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountStatusKind {
    Normal,
    Low,
    Critical,
    Exhausted,
    Loading,
    Stale,
    Failed,
    Unknown,
}

/// Presentation-only data consumed by an account card.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountCardViewModel {
    pub id: String,
    pub name: String,
    pub provider_name: String,
    pub status_text: String,
    pub status_kind: AccountStatusKind,
    pub remaining_text: String,
    pub total_text: String,
    pub used_text: String,
    pub usage_percent_text: String,
    pub remaining_percent_text: String,
    pub usage_ratio: f32,
    /// Clamped remaining ratio used by the remaining-capacity progress bar.
    pub remaining_ratio: f32,
    pub estimated_reset_text: String,
    /// Compact relative time shown in the overview card.
    pub last_updated_text: String,
    /// Full local timestamp used by tooltips and the details page.
    pub last_updated_full_text: String,
    pub recent_error_text: String,
    pub is_refreshing: bool,
    pub has_snapshot: bool,
    pub has_valid_usage: bool,
    pub is_over_quota: bool,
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
