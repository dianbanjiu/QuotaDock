use serde::{Deserialize, Serialize};

use crate::i18n::Locale;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GeneralSettings {
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub start_with_windows: bool,
    pub refresh_interval_minutes: u32,
    pub request_timeout_seconds: u32,
    pub traffic_unit: TrafficUnit,
    pub theme: ThemeMode,
    pub auto_refresh_enabled: bool,
    pub locale: Locale,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            start_minimized: true,
            close_to_tray: true,
            start_with_windows: false,
            refresh_interval_minutes: 60,
            request_timeout_seconds: 15,
            traffic_unit: TrafficUnit::Decimal,
            theme: ThemeMode::System,
            auto_refresh_enabled: true,
            locale: Locale::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct NotificationSettings {
    pub enabled: bool,
    pub low_remaining_percent: u8,
    pub critical_remaining_percent: u8,
    pub low_remaining_bytes: Option<u64>,
    pub notify_on_reset: bool,
    pub notify_after_consecutive_failures: u32,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            low_remaining_percent: 20,
            critical_remaining_percent: 10,
            low_remaining_bytes: None,
            notify_on_reset: true,
            notify_after_consecutive_failures: 3,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrafficUnit {
    Decimal,
    Binary,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum TrafficAlertLevel {
    Normal,
    Low,
    Critical,
    Exhausted,
}
