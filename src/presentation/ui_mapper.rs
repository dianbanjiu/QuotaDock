use chrono::{DateTime, Local, Utc};

use crate::domain::{
    AccountQueryState, GeneralSettings, NotificationSettings, ProviderKind, SubscriptionAccount,
    TrafficAlertLevel, TrafficSnapshot, TrafficUnit,
};
use crate::presentation::state::{AccountViewState, TrayIconStatus, TrayViewState};
use crate::services::alert_service::alert_level_for;

pub fn account_view_state(
    account: Option<&SubscriptionAccount>,
    query_state: &AccountQueryState,
    unit: TrafficUnit,
) -> AccountViewState {
    let account_name = account
        .map(|account| account.name.clone())
        .unwrap_or_else(|| "No account configured".to_string());
    let provider_name = account
        .map(|account| provider_name(account.provider).to_string())
        .unwrap_or_else(|| "Just My Socks".to_string());

    match query_state {
        AccountQueryState::NeverFetched => {
            empty_state(account_name, provider_name, "Never fetched", false)
        }
        AccountQueryState::Loading => empty_state(account_name, provider_name, "Loading", true),
        AccountQueryState::Available(snapshot) => snapshot_state(
            account_name,
            provider_name,
            snapshot,
            unit,
            "Available".to_string(),
            false,
        ),
        AccountQueryState::Stale {
            snapshot,
            last_error,
        } => snapshot_state(
            account_name,
            provider_name,
            snapshot,
            unit,
            format!("Stale: {last_error}"),
            false,
        ),
        AccountQueryState::Failed { error } => empty_state(
            account_name,
            provider_name,
            &format!("Failed: {error}"),
            false,
        ),
    }
}

pub fn format_bytes(bytes: u64, unit: TrafficUnit) -> String {
    let (base, labels) = match unit {
        TrafficUnit::Decimal => (1000_f64, ["B", "KB", "MB", "GB", "TB", "PB"]),
        TrafficUnit::Binary => (1024_f64, ["B", "KiB", "MiB", "GiB", "TiB", "PiB"]),
    };

    let mut value = bytes as f64;
    let mut label_index = 0;
    while value >= base && label_index + 1 < labels.len() {
        value /= base;
        label_index += 1;
    }

    if label_index == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", labels[label_index])
    }
}

pub fn format_ratio(ratio: f64) -> String {
    let percent = (ratio * 100.0).clamp(0.0, 9999.99);
    format!("{percent:.2}%")
}

pub fn tray_view_state(
    account: Option<&SubscriptionAccount>,
    query_state: &AccountQueryState,
    general: &GeneralSettings,
    notifications: &NotificationSettings,
    auto_refresh_paused: bool,
) -> TrayViewState {
    let account_title = account
        .map(|account| account.name.clone())
        .unwrap_or_else(|| "No account configured".to_string());
    let refresh_mode_title = if !general.auto_refresh_enabled {
        "Automatic Refresh Disabled".to_string()
    } else if auto_refresh_paused {
        "Resume Automatic Refresh".to_string()
    } else {
        "Pause Automatic Refresh".to_string()
    };
    let startup_title = if general.start_with_windows {
        "Disable Start with Windows".to_string()
    } else {
        "Enable Start with Windows".to_string()
    };

    match snapshot_for_tray(query_state) {
        Some(snapshot) => {
            let remaining = format_bytes(snapshot.remaining_bytes, general.traffic_unit);
            let total = format_bytes(snapshot.total_bytes, general.traffic_unit);
            let reset = snapshot
                .estimated_next_reset_at
                .map(format_reset_date)
                .unwrap_or_else(|| "Unknown reset date".to_string());
            let status = match query_state {
                AccountQueryState::Stale { .. } => TrayIconStatus::Error,
                _ => icon_status_for_alert(alert_level_for(snapshot, notifications)),
            };

            TrayViewState {
                tooltip: format!("{account_title}: {remaining} remaining, {reset}"),
                account_title,
                remaining_title: format!("Remaining {remaining} / {total}"),
                reset_title: format!("Estimated reset {reset}"),
                refresh_mode_title,
                startup_title,
                icon_status: status,
            }
        }
        None => {
            let detail = match query_state {
                AccountQueryState::Failed { error } => format!("Refresh failed: {error}"),
                AccountQueryState::Loading => "Refreshing...".to_string(),
                _ => "No traffic data".to_string(),
            };
            TrayViewState {
                tooltip: format!("QuotaDock: {detail}"),
                account_title,
                remaining_title: detail,
                reset_title: "Estimated reset -".to_string(),
                refresh_mode_title,
                startup_title,
                icon_status: TrayIconStatus::Error,
            }
        }
    }
}

fn snapshot_state(
    account_name: String,
    provider_name: String,
    snapshot: &TrafficSnapshot,
    unit: TrafficUnit,
    query_status: String,
    is_refreshing: bool,
) -> AccountViewState {
    AccountViewState {
        account_name,
        provider_name,
        total_traffic: format_bytes(snapshot.total_bytes, unit),
        used_traffic: format_bytes(snapshot.used_bytes, unit),
        remaining_traffic: format_bytes(snapshot.remaining_bytes, unit),
        usage_ratio: format_ratio(snapshot.usage_ratio),
        remaining_ratio: format_ratio(snapshot.remaining_ratio),
        estimated_reset_date: snapshot
            .estimated_next_reset_at
            .map(format_local_datetime)
            .unwrap_or_else(|| "Unknown".to_string()),
        last_success_update: format_utc_datetime(snapshot.fetched_at),
        query_status,
        is_refreshing,
        has_snapshot: true,
        usage_ratio_value: snapshot.usage_ratio.clamp(0.0, 1.0) as f32,
    }
}

fn empty_state(
    account_name: String,
    provider_name: String,
    query_status: &str,
    is_refreshing: bool,
) -> AccountViewState {
    AccountViewState {
        account_name,
        provider_name,
        total_traffic: "-".to_string(),
        used_traffic: "-".to_string(),
        remaining_traffic: "-".to_string(),
        usage_ratio: "-".to_string(),
        remaining_ratio: "-".to_string(),
        estimated_reset_date: "-".to_string(),
        last_success_update: "-".to_string(),
        query_status: query_status.to_string(),
        is_refreshing,
        has_snapshot: false,
        usage_ratio_value: 0.0,
    }
}

fn provider_name(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::JustMySocks => "Just My Socks",
    }
}

fn snapshot_for_tray(query_state: &AccountQueryState) -> Option<&TrafficSnapshot> {
    match query_state {
        AccountQueryState::Available(snapshot)
        | AccountQueryState::Stale {
            snapshot,
            last_error: _,
        } => Some(snapshot),
        AccountQueryState::NeverFetched
        | AccountQueryState::Loading
        | AccountQueryState::Failed { .. } => None,
    }
}

fn icon_status_for_alert(level: TrafficAlertLevel) -> TrayIconStatus {
    match level {
        TrafficAlertLevel::Normal => TrayIconStatus::Normal,
        TrafficAlertLevel::Low => TrayIconStatus::Warning,
        TrafficAlertLevel::Critical | TrafficAlertLevel::Exhausted => TrayIconStatus::Critical,
    }
}

fn format_reset_date(value: DateTime<Local>) -> String {
    value.format("%Y-%m-%d").to_string()
}

fn format_local_datetime(value: DateTime<Local>) -> String {
    value.format("%Y-%m-%d %H:%M").to_string()
}

fn format_utc_datetime(value: DateTime<Utc>) -> String {
    value
        .with_timezone(&Local)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

#[cfg(test)]
mod tests {
    use chrono::{Local, TimeZone, Utc};
    use uuid::Uuid;

    use super::*;
    use crate::domain::{SnapshotSource, SubscriptionAccount};

    #[test]
    fn formats_decimal_and_binary_bytes_from_single_service() {
        assert_eq!(format_bytes(1_500_000_000, TrafficUnit::Decimal), "1.50 GB");
        assert_eq!(format_bytes(1_610_612_736, TrafficUnit::Binary), "1.50 GiB");
        assert_eq!(format_bytes(999, TrafficUnit::Decimal), "999 B");
    }

    #[test]
    fn formats_ratios_as_percentages() {
        assert_eq!(format_ratio(0.2443785149), "24.44%");
        assert_eq!(format_ratio(0.0), "0.00%");
        assert_eq!(format_ratio(1.25), "125.00%");
    }

    #[test]
    fn maps_empty_state_without_zeroing_as_real_data() {
        let view = account_view_state(None, &AccountQueryState::NeverFetched, TrafficUnit::Decimal);

        assert_eq!(view.query_status, "Never fetched");
        assert_eq!(view.total_traffic, "-");
        assert!(!view.has_snapshot);
    }

    #[test]
    fn maps_cache_state_with_snapshot_values() {
        let account = account();
        let view = account_view_state(
            Some(&account),
            &AccountQueryState::Available(snapshot(account.id)),
            TrafficUnit::Decimal,
        );

        assert_eq!(view.account_name, "Primary");
        assert_eq!(view.provider_name, "Just My Socks");
        assert_eq!(view.total_traffic, "100.00 GB");
        assert_eq!(view.used_traffic, "24.00 GB");
        assert_eq!(view.remaining_traffic, "76.00 GB");
        assert_eq!(view.usage_ratio, "24.00%");
        assert!(view.has_snapshot);
    }

    #[test]
    fn maps_failed_state_without_snapshot() {
        let account = account();
        let view = account_view_state(
            Some(&account),
            &AccountQueryState::Failed {
                error: "request timeout".to_string(),
            },
            TrafficUnit::Decimal,
        );

        assert_eq!(view.query_status, "Failed: request timeout");
        assert_eq!(view.remaining_traffic, "-");
        assert!(!view.has_snapshot);
    }

    #[test]
    fn maps_stale_state_with_cached_snapshot_instead_of_zeroes() {
        let account = account();
        let view = account_view_state(
            Some(&account),
            &AccountQueryState::Stale {
                snapshot: snapshot(account.id),
                last_error: "network failed".to_string(),
            },
            TrafficUnit::Decimal,
        );

        assert!(view.query_status.contains("Stale"));
        assert_eq!(view.remaining_traffic, "76.00 GB");
        assert_ne!(view.last_success_update, "-");
        assert!(view.has_snapshot);
    }

    #[test]
    fn maps_tray_icon_status_from_remaining_thresholds() {
        let account = account();
        let settings = NotificationSettings::default();
        let general = GeneralSettings::default();

        let normal = tray_view_state(
            Some(&account),
            &AccountQueryState::Available(snapshot(account.id)),
            &general,
            &settings,
            false,
        );
        let warning = tray_view_state(
            Some(&account),
            &AccountQueryState::Available(snapshot_with_remaining(account.id, 15)),
            &general,
            &settings,
            false,
        );
        let critical = tray_view_state(
            Some(&account),
            &AccountQueryState::Available(snapshot_with_remaining(account.id, 8)),
            &general,
            &settings,
            false,
        );
        let failed = tray_view_state(
            Some(&account),
            &AccountQueryState::Failed {
                error: "timeout".to_string(),
            },
            &general,
            &settings,
            false,
        );

        assert_eq!(normal.icon_status, TrayIconStatus::Normal);
        assert_eq!(warning.icon_status, TrayIconStatus::Warning);
        assert_eq!(critical.icon_status, TrayIconStatus::Critical);
        assert_eq!(failed.icon_status, TrayIconStatus::Error);
    }

    #[test]
    fn settings_debug_redacts_query_url() {
        let settings = crate::services::SettingsViewState {
            account_name: "Primary".to_string(),
            just_my_socks_query_url: "https://example.test/path?token=secret".to_string(),
            query_url_revealed: true,
        };

        let rendered = format!("{settings:?}");

        assert!(rendered.contains("<redacted>"));
        assert!(!rendered.contains("token=secret"));
        assert!(!rendered.contains("https://example.test"));
    }

    fn account() -> SubscriptionAccount {
        SubscriptionAccount {
            id: Uuid::new_v4(),
            name: "Primary".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: "credential".to_string(),
            refresh_interval_minutes: None,
        }
    }

    fn snapshot(account_id: Uuid) -> TrafficSnapshot {
        snapshot_with_remaining(account_id, 76)
    }

    fn snapshot_with_remaining(account_id: Uuid, remaining_percent: u8) -> TrafficSnapshot {
        let reset_at = match Local.with_ymd_and_hms(2026, 8, 6, 0, 0, 0) {
            chrono::LocalResult::Single(value) => Some(value),
            chrono::LocalResult::Ambiguous(value, _) => Some(value),
            chrono::LocalResult::None => None,
        };
        let total_bytes = 100_000_000_000;
        let remaining_bytes = total_bytes * u64::from(remaining_percent) / 100;
        let used_bytes = total_bytes.saturating_sub(remaining_bytes);
        TrafficSnapshot {
            account_id,
            provider: ProviderKind::JustMySocks,
            total_bytes,
            used_bytes,
            remaining_bytes,
            usage_ratio: used_bytes as f64 / total_bytes as f64,
            remaining_ratio: remaining_bytes as f64 / total_bytes as f64,
            reset_day_of_month: Some(6),
            estimated_next_reset_at: reset_at,
            fetched_at: Utc
                .with_ymd_and_hms(2026, 7, 19, 8, 30, 0)
                .single()
                .expect("valid test timestamp"),
            source: SnapshotSource::Cache,
        }
    }
}
