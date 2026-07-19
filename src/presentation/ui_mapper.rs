use chrono::{DateTime, Local, Utc};

use crate::domain::{
    AccountQueryState, ProviderKind, SubscriptionAccount, TrafficSnapshot, TrafficUnit,
};
use crate::presentation::state::AccountViewState;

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
        let reset_at = match Local.with_ymd_and_hms(2026, 8, 6, 0, 0, 0) {
            chrono::LocalResult::Single(value) => Some(value),
            chrono::LocalResult::Ambiguous(value, _) => Some(value),
            chrono::LocalResult::None => None,
        };
        TrafficSnapshot {
            account_id,
            provider: ProviderKind::JustMySocks,
            total_bytes: 100_000_000_000,
            used_bytes: 24_000_000_000,
            remaining_bytes: 76_000_000_000,
            usage_ratio: 0.24,
            remaining_ratio: 0.76,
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
