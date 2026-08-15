use chrono::{DateTime, Local, Utc};

use crate::domain::{
    AccountQueryState, GeneralSettings, NotificationSettings, ProviderKind, SubscriptionAccount,
    TrafficAlertLevel, TrafficSnapshot, TrafficUnit,
};
use crate::i18n::{Key, Locale, prefixed_error, translate};
use crate::presentation::state::{
    AccountCardViewModel, AccountStatusKind, TrayIconStatus, TrayViewState,
};
use crate::services::alert_service::alert_level_for;

pub fn account_card_view_model(
    account: &SubscriptionAccount,
    query_state: &AccountQueryState,
    unit: TrafficUnit,
    is_refreshing: bool,
    locale: Locale,
) -> AccountCardViewModel {
    let mut view = match query_state {
        AccountQueryState::NeverFetched => empty_card(
            account,
            translate(locale, Key::NeverFetched),
            AccountStatusKind::Unknown,
            is_refreshing,
            locale,
        ),
        AccountQueryState::Loading => empty_card(
            account,
            translate(locale, Key::Loading),
            AccountStatusKind::Loading,
            true,
            locale,
        ),
        AccountQueryState::Available(snapshot) => {
            snapshot_state(account, snapshot, unit, None, is_refreshing, locale)
        }
        AccountQueryState::Stale {
            snapshot,
            last_error,
        } => snapshot_state(
            account,
            snapshot,
            unit,
            Some(last_error),
            is_refreshing,
            locale,
        ),
        AccountQueryState::Failed { error } => {
            let mut view = empty_card(
                account,
                translate(locale, Key::Failed),
                AccountStatusKind::Failed,
                is_refreshing,
                locale,
            );
            view.recent_error_text = prefixed_error(locale, Key::Failed, error);
            view
        }
    };
    if !account.enabled {
        view.status_text = translate(locale, Key::Disabled).to_string();
        view.status_kind = AccountStatusKind::Unknown;
        view.is_refreshing = false;
    }
    view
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
    locale: Locale,
) -> TrayViewState {
    let account_title = account
        .map(|account| account.name.clone())
        .unwrap_or_else(|| translate(locale, Key::NoAccounts).to_string());
    let refresh_mode_title = if !general.auto_refresh_enabled {
        translate(locale, Key::TrayAutoRefreshDisabled).to_string()
    } else if auto_refresh_paused {
        translate(locale, Key::TrayResumeAutoRefresh).to_string()
    } else {
        translate(locale, Key::TrayPauseAutoRefresh).to_string()
    };
    let startup_title = if general.start_with_windows {
        translate(locale, Key::TrayDisableStartup).to_string()
    } else {
        translate(locale, Key::TrayEnableStartup).to_string()
    };

    match snapshot_for_tray(query_state) {
        Some(snapshot) => {
            let remaining = format_bytes(snapshot.remaining_bytes, general.traffic_unit);
            let total = format_bytes(snapshot.total_bytes, general.traffic_unit);
            let reset = snapshot
                .estimated_next_reset_at
                .map(format_reset_date)
                .unwrap_or_else(|| translate(locale, Key::UnknownResetDate).to_string());
            let status = match query_state {
                AccountQueryState::Stale { .. } => TrayIconStatus::Error,
                _ => icon_status_for_alert(alert_level_for(snapshot, notifications)),
            };

            TrayViewState {
                tooltip: format!(
                    "{account_title}: {} {remaining}, {reset}",
                    translate(locale, Key::TrafficRemaining)
                ),
                account_title,
                remaining_title: format!(
                    "{} {remaining} / {total}",
                    translate(locale, Key::TrafficRemaining)
                ),
                reset_title: format!("{} {reset}", translate(locale, Key::EstimatedReset)),
                refresh_mode_title,
                startup_title,
                icon_status: status,
            }
        }
        None => {
            let detail = match query_state {
                AccountQueryState::Failed { error } => prefixed_error(locale, Key::Failed, error),
                AccountQueryState::Loading => translate(locale, Key::Refreshing).to_string(),
                _ => translate(locale, Key::NoTrafficData).to_string(),
            };
            TrayViewState {
                tooltip: format!("QuotaDock: {detail}"),
                account_title,
                remaining_title: detail,
                reset_title: format!("{} -", translate(locale, Key::EstimatedReset)),
                refresh_mode_title,
                startup_title,
                icon_status: TrayIconStatus::Error,
            }
        }
    }
}

fn snapshot_state(
    account: &SubscriptionAccount,
    snapshot: &TrafficSnapshot,
    unit: TrafficUnit,
    stale_error: Option<&String>,
    is_refreshing: bool,
    locale: Locale,
) -> AccountCardViewModel {
    let has_valid_usage = snapshot.total_bytes > 0;
    let raw_usage_ratio = if has_valid_usage {
        snapshot.used_bytes as f64 / snapshot.total_bytes as f64
    } else {
        0.0
    };
    let usage_ratio = raw_usage_ratio.clamp(0.0, 1.0) as f32;
    let remaining_ratio = if has_valid_usage {
        (snapshot.remaining_bytes as f64 / snapshot.total_bytes as f64).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let is_over_quota = has_valid_usage && snapshot.used_bytes > snapshot.total_bytes;
    let status_kind = if stale_error.is_some() {
        AccountStatusKind::Stale
    } else {
        traffic_status(snapshot, has_valid_usage)
    };
    let status_text = match stale_error {
        Some(_) => translate(locale, Key::Stale).to_string(),
        None if is_over_quota => translate(locale, Key::OverQuota).to_string(),
        None => translate(locale, Key::Available).to_string(),
    };

    AccountCardViewModel {
        id: account.id.to_string(),
        name: account.name.clone(),
        provider_name: provider_name(account.provider).to_string(),
        status_text,
        status_kind,
        total_text: format_bytes(snapshot.total_bytes, unit),
        used_text: format_bytes(snapshot.used_bytes, unit),
        remaining_text: format_bytes(snapshot.remaining_bytes, unit),
        usage_percent_text: if has_valid_usage {
            format_ratio(raw_usage_ratio)
        } else {
            translate(locale, Key::Unknown).to_string()
        },
        remaining_percent_text: if has_valid_usage {
            format_ratio(snapshot.remaining_bytes as f64 / snapshot.total_bytes as f64)
        } else {
            translate(locale, Key::Unknown).to_string()
        },
        usage_ratio,
        remaining_ratio,
        estimated_reset_text: snapshot
            .estimated_next_reset_at
            .map(format_reset_date)
            .unwrap_or_else(|| translate(locale, Key::Unknown).to_string()),
        last_updated_text: format_relative_update_time(snapshot.fetched_at, Utc::now(), locale),
        last_updated_full_text: format_utc_datetime(snapshot.fetched_at),
        recent_error_text: stale_error.cloned().unwrap_or_else(|| "-".to_string()),
        is_refreshing,
        has_snapshot: true,
        has_valid_usage,
        is_over_quota,
    }
}

fn empty_card(
    account: &SubscriptionAccount,
    status_text: &str,
    status_kind: AccountStatusKind,
    is_refreshing: bool,
    locale: Locale,
) -> AccountCardViewModel {
    AccountCardViewModel {
        id: account.id.to_string(),
        name: account.name.clone(),
        provider_name: provider_name(account.provider).to_string(),
        status_text: status_text.to_string(),
        status_kind,
        remaining_text: "-".to_string(),
        total_text: "-".to_string(),
        used_text: "-".to_string(),
        usage_percent_text: translate(locale, Key::Unknown).to_string(),
        remaining_percent_text: translate(locale, Key::Unknown).to_string(),
        usage_ratio: 0.0,
        remaining_ratio: 0.0,
        estimated_reset_text: "-".to_string(),
        last_updated_text: "-".to_string(),
        last_updated_full_text: "-".to_string(),
        recent_error_text: "-".to_string(),
        is_refreshing,
        has_snapshot: false,
        has_valid_usage: false,
        is_over_quota: false,
    }
}

fn traffic_status(snapshot: &TrafficSnapshot, has_valid_usage: bool) -> AccountStatusKind {
    if !has_valid_usage {
        return AccountStatusKind::Unknown;
    }

    let remaining_ratio = snapshot.remaining_bytes as f64 / snapshot.total_bytes as f64;
    if snapshot.remaining_bytes == 0 {
        AccountStatusKind::Exhausted
    } else if remaining_ratio <= 0.10 {
        AccountStatusKind::Critical
    } else if remaining_ratio <= 0.20 {
        AccountStatusKind::Low
    } else {
        AccountStatusKind::Normal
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

fn format_utc_datetime(value: DateTime<Utc>) -> String {
    value
        .with_timezone(&Local)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

fn format_relative_update_time(value: DateTime<Utc>, now: DateTime<Utc>, locale: Locale) -> String {
    let elapsed = now.signed_duration_since(value);
    let seconds = elapsed.num_seconds().max(0);
    if seconds < 60 {
        return match locale {
            Locale::ZhCn => "刚刚更新",
            Locale::ZhTw => "剛剛更新",
            Locale::En => "Just updated",
        }
        .to_string();
    }

    let minutes = elapsed.num_minutes().max(1);
    if minutes < 60 {
        return match locale {
            Locale::ZhCn => format!("{minutes} 分钟前"),
            Locale::ZhTw => format!("{minutes} 分鐘前"),
            Locale::En if minutes == 1 => "1 minute ago".to_string(),
            Locale::En => format!("{minutes} minutes ago"),
        };
    }

    let local_value = value.with_timezone(&Local);
    let local_now = now.with_timezone(&Local);
    if local_now.date_naive().pred_opt() == Some(local_value.date_naive()) {
        let time = local_value.format("%H:%M");
        return match locale {
            Locale::ZhCn => format!("昨天 {time}"),
            Locale::ZhTw => format!("昨天 {time}"),
            Locale::En => format!("Yesterday {time}"),
        };
    }

    let hours = elapsed.num_hours().max(1);
    if hours < 24 {
        return match locale {
            Locale::ZhCn => format!("{hours} 小时前"),
            Locale::ZhTw => format!("{hours} 小時前"),
            Locale::En if hours == 1 => "1 hour ago".to_string(),
            Locale::En => format!("{hours} hours ago"),
        };
    }

    let days = elapsed.num_days().max(1);
    match locale {
        Locale::ZhCn | Locale::ZhTw => format!("{days} 天前"),
        Locale::En if days == 1 => "1 day ago".to_string(),
        Locale::En => format!("{days} days ago"),
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Local, TimeZone, Utc};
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
    fn formats_relative_update_times_without_second_level_refresh() {
        let now = local_datetime(2026, 7, 20, 10, 0).with_timezone(&Utc);
        let yesterday = local_datetime(2026, 7, 19, 22, 30).with_timezone(&Utc);

        assert_eq!(
            format_relative_update_time(now - Duration::seconds(20), now, Locale::ZhCn),
            "刚刚更新"
        );
        assert_eq!(
            format_relative_update_time(now - Duration::minutes(3), now, Locale::ZhTw),
            "3 分鐘前"
        );
        assert_eq!(
            format_relative_update_time(now - Duration::hours(2), now, Locale::En),
            "2 hours ago"
        );
        assert_eq!(
            format_relative_update_time(yesterday, now, Locale::En),
            "Yesterday 22:30"
        );
    }

    #[test]
    fn account_card_preserves_long_names_and_full_update_tooltips() {
        let mut account = account();
        account.name = "Just My Socks primary subscription account".to_string();

        let view = account_card_view_model(
            &account,
            &AccountQueryState::Available(snapshot(account.id)),
            TrafficUnit::Decimal,
            false,
            Locale::En,
        );

        assert_eq!(view.name, account.name);
        assert!(!view.name.contains("..."));
        assert_eq!(view.estimated_reset_text, "2026-08-06");
        assert_ne!(view.last_updated_text, view.last_updated_full_text);
        assert_eq!(view.last_updated_full_text.len(), 16);
    }

    #[test]
    fn maps_empty_state_without_zeroing_as_real_data() {
        let account = account();
        let view = account_card_view_model(
            &account,
            &AccountQueryState::NeverFetched,
            TrafficUnit::Decimal,
            false,
            Locale::En,
        );

        assert_eq!(view.status_text, "Never fetched");
        assert_eq!(view.total_text, "-");
        assert_eq!(view.status_kind, AccountStatusKind::Unknown);
        assert!(!view.has_snapshot);
    }

    #[test]
    fn changing_locale_regenerates_view_model_text_without_changing_data() {
        let account = account();
        let query = AccountQueryState::NeverFetched;
        let english =
            account_card_view_model(&account, &query, TrafficUnit::Decimal, false, Locale::En);
        let simplified =
            account_card_view_model(&account, &query, TrafficUnit::Decimal, false, Locale::ZhCn);

        assert_eq!(english.id, simplified.id);
        assert_eq!(english.name, simplified.name);
        assert_eq!(english.status_text, "Never fetched");
        assert_eq!(simplified.status_text, "尚未获取");
    }

    #[test]
    fn maps_cache_state_with_snapshot_values() {
        let account = account();
        let view = account_card_view_model(
            &account,
            &AccountQueryState::Available(snapshot(account.id)),
            TrafficUnit::Decimal,
            false,
            Locale::En,
        );

        assert_eq!(view.name, "Primary");
        assert_eq!(view.provider_name, "Just My Socks");
        assert_eq!(view.total_text, "100.00 GB");
        assert_eq!(view.used_text, "24.00 GB");
        assert_eq!(view.remaining_text, "76.00 GB");
        assert_eq!(view.usage_percent_text, "24.00%");
        assert_eq!(view.usage_ratio, 0.24);
        assert_eq!(view.remaining_ratio, 0.76);
        assert_eq!(view.status_kind, AccountStatusKind::Normal);
        assert!(view.has_snapshot);
        assert!(view.has_valid_usage);
    }

    #[test]
    fn maps_failed_state_without_snapshot() {
        let account = account();
        let view = account_card_view_model(
            &account,
            &AccountQueryState::Failed {
                error: "request timeout".to_string(),
            },
            TrafficUnit::Decimal,
            false,
            Locale::En,
        );

        assert_eq!(view.status_text, "Failed");
        assert_eq!(view.recent_error_text, "Failed: request timeout");
        assert_eq!(view.remaining_text, "-");
        assert_eq!(view.status_kind, AccountStatusKind::Failed);
        assert!(!view.has_snapshot);
    }

    #[test]
    fn maps_stale_state_with_cached_snapshot_instead_of_zeroes() {
        let account = account();
        let view = account_card_view_model(
            &account,
            &AccountQueryState::Stale {
                snapshot: snapshot(account.id),
                last_error: "network failed".to_string(),
            },
            TrafficUnit::Decimal,
            false,
            Locale::En,
        );

        assert_eq!(view.status_text, "Stale");
        assert_eq!(view.recent_error_text, "network failed");
        assert_eq!(view.status_kind, AccountStatusKind::Stale);
        assert_eq!(view.remaining_text, "76.00 GB");
        assert_ne!(view.last_updated_text, "-");
        assert!(view.has_snapshot);
    }

    #[test]
    fn maps_loading_and_explicit_refresh_state() {
        let account = account();
        let loading = account_card_view_model(
            &account,
            &AccountQueryState::Loading,
            TrafficUnit::Decimal,
            false,
            Locale::En,
        );
        let refreshing = account_card_view_model(
            &account,
            &AccountQueryState::Available(snapshot(account.id)),
            TrafficUnit::Decimal,
            true,
            Locale::En,
        );

        assert_eq!(loading.status_kind, AccountStatusKind::Loading);
        assert!(loading.is_refreshing);
        assert!(refreshing.is_refreshing);
        assert!(refreshing.has_snapshot);
    }

    #[test]
    fn clamps_progress_ratio_and_marks_over_quota() {
        let account = account();
        let snapshot = snapshot_with_values(account.id, 100_000_000_000, 125_000_000_000, 0);
        let view = account_card_view_model(
            &account,
            &AccountQueryState::Available(snapshot),
            TrafficUnit::Decimal,
            false,
            Locale::En,
        );

        assert_eq!(view.usage_ratio, 1.0);
        assert_eq!(view.remaining_ratio, 0.0);
        assert_eq!(view.usage_percent_text, "125.00%");
        assert_eq!(view.status_text, "Over quota");
        assert_eq!(view.status_kind, AccountStatusKind::Exhausted);
        assert!(view.is_over_quota);
    }

    #[test]
    fn treats_zero_total_as_unknown_usage() {
        let account = account();
        let snapshot = snapshot_with_values(account.id, 0, 10, 0);
        let view = account_card_view_model(
            &account,
            &AccountQueryState::Available(snapshot),
            TrafficUnit::Decimal,
            false,
            Locale::En,
        );

        assert_eq!(view.usage_ratio, 0.0);
        assert_eq!(view.remaining_ratio, 0.0);
        assert_eq!(view.usage_percent_text, "Unknown");
        assert_eq!(view.status_kind, AccountStatusKind::Unknown);
        assert!(!view.has_valid_usage);
    }

    #[test]
    fn maps_progress_boundaries_for_left_aligned_fill() {
        let account = account();
        for (used, expected) in [
            (0, 0.0_f32),
            (25_520_000_000, 0.2552_f32),
            (100_000_000_000, 1.0_f32),
            (120_000_000_000, 1.0_f32),
        ] {
            let remaining = 100_000_000_000_u64.saturating_sub(used);
            let snapshot = snapshot_with_values(account.id, 100_000_000_000, used, remaining);
            let view = account_card_view_model(
                &account,
                &AccountQueryState::Available(snapshot),
                TrafficUnit::Decimal,
                false,
                Locale::En,
            );

            assert!((view.usage_ratio - expected).abs() < f32::EPSILON);
        }
    }

    #[test]
    fn maps_remaining_progress_to_remaining_capacity() {
        let account = account();
        for (remaining, expected) in [
            (0, 0.0_f32),
            (25_520_000_000, 0.2552_f32),
            (100_000_000_000, 1.0_f32),
            (120_000_000_000, 1.0_f32),
        ] {
            let total = 100_000_000_000_u64;
            let used = total.saturating_sub(remaining);
            let snapshot = snapshot_with_values(account.id, total, used, remaining);
            let view = account_card_view_model(
                &account,
                &AccountQueryState::Available(snapshot),
                TrafficUnit::Decimal,
                false,
                Locale::En,
            );

            assert!((view.remaining_ratio - expected).abs() < f32::EPSILON);
        }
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
            Locale::En,
        );
        let warning = tray_view_state(
            Some(&account),
            &AccountQueryState::Available(snapshot_with_remaining(account.id, 15)),
            &general,
            &settings,
            false,
            Locale::En,
        );
        let critical = tray_view_state(
            Some(&account),
            &AccountQueryState::Available(snapshot_with_remaining(account.id, 8)),
            &general,
            &settings,
            false,
            Locale::En,
        );
        let failed = tray_view_state(
            Some(&account),
            &AccountQueryState::Failed {
                error: "timeout".to_string(),
            },
            &general,
            &settings,
            false,
            Locale::En,
        );

        assert_eq!(normal.icon_status, TrayIconStatus::Normal);
        assert_eq!(warning.icon_status, TrayIconStatus::Warning);
        assert_eq!(critical.icon_status, TrayIconStatus::Critical);
        assert_eq!(failed.icon_status, TrayIconStatus::Error);
    }

    #[test]
    fn tray_text_tracks_locale() {
        let general = GeneralSettings::default();
        let notifications = NotificationSettings::default();
        let english = tray_view_state(
            None,
            &AccountQueryState::NeverFetched,
            &general,
            &notifications,
            false,
            Locale::En,
        );
        let traditional = tray_view_state(
            None,
            &AccountQueryState::NeverFetched,
            &general,
            &notifications,
            false,
            Locale::ZhTw,
        );

        assert_eq!(english.remaining_title, "No traffic data");
        assert_eq!(traditional.remaining_title, "暫無流量資料");
        assert_ne!(english.refresh_mode_title, traditional.refresh_mode_title);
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

    fn local_datetime(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Local> {
        match Local.with_ymd_and_hms(year, month, day, hour, minute, 0) {
            chrono::LocalResult::Single(value) | chrono::LocalResult::Ambiguous(value, _) => value,
            chrono::LocalResult::None => panic!("valid local test timestamp"),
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
        snapshot_with_values_and_reset(
            account_id,
            total_bytes,
            used_bytes,
            remaining_bytes,
            reset_at,
        )
    }

    fn snapshot_with_values(
        account_id: Uuid,
        total_bytes: u64,
        used_bytes: u64,
        remaining_bytes: u64,
    ) -> TrafficSnapshot {
        snapshot_with_values_and_reset(account_id, total_bytes, used_bytes, remaining_bytes, None)
    }

    fn snapshot_with_values_and_reset(
        account_id: Uuid,
        total_bytes: u64,
        used_bytes: u64,
        remaining_bytes: u64,
        estimated_next_reset_at: Option<chrono::DateTime<Local>>,
    ) -> TrafficSnapshot {
        TrafficSnapshot {
            account_id,
            provider: ProviderKind::JustMySocks,
            total_bytes,
            used_bytes,
            remaining_bytes,
            usage_ratio: if total_bytes == 0 {
                f64::NAN
            } else {
                used_bytes as f64 / total_bytes as f64
            },
            remaining_ratio: if total_bytes == 0 {
                f64::NAN
            } else {
                remaining_bytes as f64 / total_bytes as f64
            },
            reset_day_of_month: Some(6),
            estimated_next_reset_at,
            fetched_at: Utc
                .with_ymd_and_hms(2026, 7, 19, 8, 30, 0)
                .single()
                .expect("valid test timestamp"),
            source: SnapshotSource::Cache,
        }
    }
}
