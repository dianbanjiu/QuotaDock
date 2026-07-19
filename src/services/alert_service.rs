use std::sync::Arc;

use chrono::{DateTime, Datelike, Local, Utc};
use thiserror::Error;
use tracing::warn;

use crate::domain::{
    NotificationSettings, SubscriptionAccount, TrafficAlertLevel, TrafficSnapshot,
};
use crate::i18n::{Key, Locale, translate};
use crate::infrastructure::cache_store::{CacheError, CacheStore};

const MIN_RESET_DROP_RATIO: f64 = 0.30;
const RESET_DATE_WINDOW_DAYS: i64 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertNotification {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Error)]
#[error("{message}")]
pub struct NotificationError {
    message: String,
}

impl NotificationError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

pub trait AlertNotifier: Send + Sync {
    fn notify(&self, notification: &AlertNotification) -> Result<(), NotificationError>;
}

#[derive(Default)]
pub struct NoopAlertNotifier;

impl AlertNotifier for NoopAlertNotifier {
    fn notify(&self, _notification: &AlertNotification) -> Result<(), NotificationError> {
        Ok(())
    }
}

pub struct AlertService {
    cache_store: CacheStore,
    notifier: Arc<dyn AlertNotifier>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuccessAlertOutcome {
    pub level: TrafficAlertLevel,
    pub reset_detected: bool,
    pub notifications_sent: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureAlertOutcome {
    pub consecutive_failures: u32,
    pub notification_sent: bool,
}

impl AlertService {
    pub fn new(cache_store: CacheStore, notifier: Arc<dyn AlertNotifier>) -> Self {
        Self {
            cache_store,
            notifier,
        }
    }

    pub fn handle_success(
        &self,
        account: &SubscriptionAccount,
        settings: &NotificationSettings,
        locale: Locale,
        previous_snapshot: Option<&TrafficSnapshot>,
        snapshot: &TrafficSnapshot,
    ) -> Result<SuccessAlertOutcome, CacheError> {
        let mut cache = self.cache_store.load_or_default()?;
        let mut entry = cache.accounts.remove(&account.id).unwrap_or_default();
        let reset_detected =
            previous_snapshot.is_some_and(|previous| traffic_reset_detected(previous, snapshot));

        if reset_detected {
            entry.last_alert_level = TrafficAlertLevel::Normal;
            entry.failure_notification_sent = false;
        }

        let level = alert_level_for(snapshot, settings);
        let mut notifications_sent = 0;

        if settings.enabled && reset_detected && settings.notify_on_reset {
            self.notify(
                account,
                AlertNotification {
                    title: translate(locale, Key::NotificationResetTitle).to_string(),
                    body: format!(
                        "{} {}",
                        account.name,
                        translate(locale, Key::NotificationResetBody)
                    ),
                },
            );
            notifications_sent += 1;
        }

        if settings.enabled && level > TrafficAlertLevel::Normal && level > entry.last_alert_level {
            self.notify(
                account,
                alert_notification_for_level(account, level, snapshot, locale),
            );
            notifications_sent += 1;
        }

        entry.snapshot = Some(snapshot.clone());
        entry.consecutive_failures = 0;
        entry.failure_notification_sent = false;
        entry.last_alert_level = level;
        cache.accounts.insert(account.id, entry);
        self.cache_store.save(&cache)?;

        Ok(SuccessAlertOutcome {
            level,
            reset_detected,
            notifications_sent,
        })
    }

    pub fn handle_failure(
        &self,
        account: &SubscriptionAccount,
        settings: &NotificationSettings,
        locale: Locale,
    ) -> Result<FailureAlertOutcome, CacheError> {
        let mut cache = self.cache_store.load_or_default()?;
        let mut entry = cache.accounts.remove(&account.id).unwrap_or_default();
        let threshold = settings.notify_after_consecutive_failures.max(1);
        let should_notify = settings.enabled
            && entry.consecutive_failures >= threshold
            && !entry.failure_notification_sent;

        if should_notify {
            self.notify(
                account,
                AlertNotification {
                    title: translate(locale, Key::NotificationFailureTitle).to_string(),
                    body: format!(
                        "{} {} {}.",
                        account.name,
                        translate(locale, Key::NotificationFailureBody),
                        entry.consecutive_failures
                    ),
                },
            );
            entry.failure_notification_sent = true;
        }

        let consecutive_failures = entry.consecutive_failures;
        cache.accounts.insert(account.id, entry);
        self.cache_store.save(&cache)?;

        Ok(FailureAlertOutcome {
            consecutive_failures,
            notification_sent: should_notify,
        })
    }

    fn notify(&self, account: &SubscriptionAccount, notification: AlertNotification) {
        if let Err(error) = self.notifier.notify(&notification) {
            warn!(
                account_id = %account.id,
                provider = ?account.provider,
                error = %error,
                "alert notification failed"
            );
        }
    }
}

pub fn alert_level_for(
    snapshot: &TrafficSnapshot,
    settings: &NotificationSettings,
) -> TrafficAlertLevel {
    if snapshot.remaining_bytes == 0 {
        return TrafficAlertLevel::Exhausted;
    }

    let remaining_percent = snapshot.remaining_ratio.clamp(0.0, 1.0) * 100.0;
    if remaining_percent <= f64::from(settings.critical_remaining_percent.min(100)) {
        TrafficAlertLevel::Critical
    } else if remaining_percent <= f64::from(settings.low_remaining_percent.min(100)) {
        TrafficAlertLevel::Low
    } else {
        TrafficAlertLevel::Normal
    }
}

pub fn traffic_reset_detected(previous: &TrafficSnapshot, current: &TrafficSnapshot) -> bool {
    if current.used_bytes >= previous.used_bytes || previous.used_bytes == 0 {
        return false;
    }

    let drop_ratio = (previous.used_bytes - current.used_bytes) as f64 / previous.used_bytes as f64;
    drop_ratio >= MIN_RESET_DROP_RATIO && is_near_expected_reset_date(previous, current.fetched_at)
}

fn is_near_expected_reset_date(previous: &TrafficSnapshot, current_time: DateTime<Utc>) -> bool {
    let current_date = current_time.with_timezone(&Local).date_naive();

    if let Some(reset_at) = previous.estimated_next_reset_at {
        let days = current_date
            .signed_duration_since(reset_at.date_naive())
            .num_days()
            .abs();
        return days <= RESET_DATE_WINDOW_DAYS;
    }

    let Some(reset_day) = previous.reset_day_of_month else {
        return false;
    };
    if !(1..=31).contains(&reset_day) {
        return false;
    }

    let day_delta = i64::from(current_date.day()) - i64::from(reset_day);
    day_delta.abs() <= RESET_DATE_WINDOW_DAYS
}

fn alert_notification_for_level(
    account: &SubscriptionAccount,
    level: TrafficAlertLevel,
    snapshot: &TrafficSnapshot,
    locale: Locale,
) -> AlertNotification {
    let remaining_percent = (snapshot.remaining_ratio.clamp(0.0, 1.0) * 100.0).round() as u8;
    let title = match level {
        TrafficAlertLevel::Normal => translate(locale, Key::NotificationNormalTitle),
        TrafficAlertLevel::Low => translate(locale, Key::NotificationLowTitle),
        TrafficAlertLevel::Critical => translate(locale, Key::NotificationCriticalTitle),
        TrafficAlertLevel::Exhausted => translate(locale, Key::NotificationExhaustedTitle),
    };

    AlertNotification {
        title: title.to_string(),
        body: format!(
            "{} {}% {}",
            account.name,
            remaining_percent,
            translate(locale, Key::NotificationRemainingBody)
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use chrono::{LocalResult, TimeZone};
    use tempfile::TempDir;
    use uuid::Uuid;

    use super::*;
    use crate::domain::{ProviderKind, SnapshotSource};
    use crate::infrastructure::cache_store::AccountCacheEntry;

    #[test]
    fn normal_to_low_notifies_once() {
        let fixture = Fixture::new();

        let outcome = fixture.handle_success(snapshot_with_remaining(100, 19));
        let repeated = fixture.handle_success(snapshot_with_remaining(110, 18));

        assert_eq!(outcome.level, TrafficAlertLevel::Low);
        assert_eq!(outcome.notifications_sent, 1);
        assert_eq!(repeated.notifications_sent, 0);
        assert_eq!(fixture.notifications().len(), 1);
    }

    #[test]
    fn low_to_critical_notifies_once() {
        let fixture = Fixture::new();

        fixture.handle_success(snapshot_with_remaining(100, 19));
        let outcome = fixture.handle_success(snapshot_with_remaining(150, 9));
        let repeated = fixture.handle_success(snapshot_with_remaining(160, 8));

        assert_eq!(outcome.level, TrafficAlertLevel::Critical);
        assert_eq!(outcome.notifications_sent, 1);
        assert_eq!(repeated.notifications_sent, 0);
        assert_eq!(fixture.notifications().len(), 2);
    }

    #[test]
    fn critical_to_exhausted_notifies_once() {
        let fixture = Fixture::new();

        fixture.handle_success(snapshot_with_remaining(100, 19));
        fixture.handle_success(snapshot_with_remaining(150, 9));
        let outcome = fixture.handle_success(snapshot_with_remaining(200, 0));
        let repeated = fixture.handle_success(snapshot_with_remaining(210, 0));

        assert_eq!(outcome.level, TrafficAlertLevel::Exhausted);
        assert_eq!(outcome.notifications_sent, 1);
        assert_eq!(repeated.notifications_sent, 0);
        assert_eq!(fixture.notifications().len(), 3);
    }

    #[test]
    fn crossing_multiple_levels_notifies_target_level() {
        let fixture = Fixture::new();

        let outcome = fixture.handle_success(snapshot_with_remaining(900, 8));

        assert_eq!(outcome.level, TrafficAlertLevel::Critical);
        assert_eq!(outcome.notifications_sent, 1);
        assert!(fixture.notifications()[0].title.contains("critical"));
    }

    #[test]
    fn notification_text_uses_selected_locale() {
        let account = account(Uuid::new_v4());
        let notification = alert_notification_for_level(
            &account,
            TrafficAlertLevel::Critical,
            &snapshot_with_remaining(900, 8),
            Locale::ZhTw,
        );

        assert_eq!(notification.title, "QuotaDock 流量嚴重不足");
        assert!(notification.body.contains("剩餘流量"));
    }

    #[test]
    fn recovery_to_normal_allows_later_alert() {
        let fixture = Fixture::new();

        fixture.handle_success(snapshot_with_remaining(100, 19));
        fixture.handle_success(snapshot_with_remaining(120, 50));
        let outcome = fixture.handle_success(snapshot_with_remaining(200, 19));

        assert_eq!(outcome.notifications_sent, 1);
        assert_eq!(fixture.notifications().len(), 2);
    }

    #[test]
    fn consecutive_failure_threshold_notifies_once() {
        let fixture = Fixture::new();

        fixture.record_failure_count(1);
        let before_threshold = fixture.handle_failure();
        fixture.record_failure_count(3);
        let at_threshold = fixture.handle_failure();
        fixture.record_failure_count(4);
        let after_threshold = fixture.handle_failure();

        assert!(!before_threshold.notification_sent);
        assert!(at_threshold.notification_sent);
        assert!(!after_threshold.notification_sent);
        assert_eq!(fixture.notifications().len(), 1);
    }

    #[test]
    fn success_clears_failure_state() {
        let fixture = Fixture::new();

        fixture.record_failure_count(2);
        fixture.handle_failure();
        fixture.handle_success(snapshot_with_remaining(100, 50));

        let entry = fixture.cache_entry();
        assert_eq!(entry.consecutive_failures, 0);
        assert!(!entry.failure_notification_sent);
    }

    #[test]
    fn small_usage_rollback_is_not_reset() {
        let previous = snapshot_at(400, 60, date_time(2026, 7, 5, 12));
        let current = snapshot_at(360, 64, date_time(2026, 7, 6, 12));

        assert!(!traffic_reset_detected(&previous, &current));
    }

    #[test]
    fn near_reset_day_and_large_drop_detects_reset() {
        let previous = snapshot_at(900, 10, date_time(2026, 7, 5, 12));
        let current = snapshot_at(80, 92, date_time(2026, 7, 6, 12));

        assert!(traffic_reset_detected(&previous, &current));
    }

    #[test]
    fn reset_clears_old_alert_state() {
        let fixture = Fixture::new();
        fixture.handle_success(snapshot_at(900, 10, date_time(2026, 7, 5, 12)));

        let outcome = fixture.handle_success(snapshot_at(80, 92, date_time(2026, 7, 6, 12)));
        let entry = fixture.cache_entry();

        assert!(outcome.reset_detected);
        assert_eq!(entry.last_alert_level, TrafficAlertLevel::Normal);
    }

    struct Fixture {
        service: AlertService,
        notifier: Arc<CapturingNotifier>,
        account: SubscriptionAccount,
        settings: NotificationSettings,
        _temp: TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            let temp = TempDir::new().expect("temp dir");
            let notifier = Arc::new(CapturingNotifier::default());
            let account_id = Uuid::new_v4();
            Self {
                service: AlertService::new(
                    CacheStore::new(temp.path().join("cache.json")),
                    notifier.clone(),
                ),
                notifier,
                account: account(account_id),
                settings: NotificationSettings::default(),
                _temp: temp,
            }
        }

        fn handle_success(&self, snapshot: TrafficSnapshot) -> SuccessAlertOutcome {
            let previous = self.cache_entry().snapshot;
            self.service
                .handle_success(
                    &self.account,
                    &self.settings,
                    Locale::En,
                    previous.as_ref(),
                    &TrafficSnapshot {
                        account_id: self.account.id,
                        ..snapshot
                    },
                )
                .expect("handle success")
        }

        fn handle_failure(&self) -> FailureAlertOutcome {
            self.service
                .handle_failure(&self.account, &self.settings, Locale::En)
                .expect("handle failure")
        }

        fn record_failure_count(&self, consecutive_failures: u32) {
            let mut cache = self
                .service
                .cache_store
                .load_or_default()
                .expect("load cache");
            let mut entry = cache.accounts.remove(&self.account.id).unwrap_or_default();
            entry.consecutive_failures = consecutive_failures;
            cache.accounts.insert(self.account.id, entry);
            self.service.cache_store.save(&cache).expect("save cache");
        }

        fn cache_entry(&self) -> AccountCacheEntry {
            self.service
                .cache_store
                .load_or_default()
                .expect("load cache")
                .accounts
                .get(&self.account.id)
                .cloned()
                .unwrap_or_default()
        }

        fn notifications(&self) -> Vec<AlertNotification> {
            self.notifier
                .notifications
                .lock()
                .expect("notifications")
                .clone()
        }
    }

    #[derive(Default)]
    struct CapturingNotifier {
        notifications: Mutex<Vec<AlertNotification>>,
    }

    impl AlertNotifier for CapturingNotifier {
        fn notify(&self, notification: &AlertNotification) -> Result<(), NotificationError> {
            self.notifications
                .lock()
                .expect("notifications")
                .push(notification.clone());
            Ok(())
        }
    }

    fn account(id: Uuid) -> SubscriptionAccount {
        SubscriptionAccount {
            id,
            name: "Test Account".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: "credential-key".to_string(),
            refresh_interval_minutes: None,
        }
    }

    fn snapshot_with_remaining(used_bytes: u64, remaining_percent: u8) -> TrafficSnapshot {
        snapshot_at(used_bytes, remaining_percent, Utc::now())
    }

    fn snapshot_at(
        used_bytes: u64,
        remaining_percent: u8,
        fetched_at: DateTime<Utc>,
    ) -> TrafficSnapshot {
        let total_bytes = 1000;
        let remaining_bytes = total_bytes * u64::from(remaining_percent) / 100;
        let reset_at = match Local.with_ymd_and_hms(2026, 7, 6, 0, 0, 0) {
            LocalResult::Single(value) => value,
            LocalResult::Ambiguous(earliest, _) => earliest,
            LocalResult::None => panic!("invalid reset date"),
        };

        TrafficSnapshot {
            account_id: Uuid::nil(),
            provider: ProviderKind::JustMySocks,
            total_bytes,
            used_bytes,
            remaining_bytes,
            usage_ratio: used_bytes as f64 / total_bytes as f64,
            remaining_ratio: f64::from(remaining_percent) / 100.0,
            reset_day_of_month: Some(6),
            estimated_next_reset_at: Some(reset_at),
            fetched_at,
            source: SnapshotSource::Network,
        }
    }

    fn date_time(year: i32, month: u32, day: u32, hour: u32) -> DateTime<Utc> {
        match Utc.with_ymd_and_hms(year, month, day, hour, 0, 0) {
            LocalResult::Single(value) => value,
            LocalResult::Ambiguous(_, _) | LocalResult::None => panic!("invalid test date"),
        }
    }
}
