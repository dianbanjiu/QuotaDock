use chrono::{DateTime, Datelike, Local, LocalResult, NaiveDate, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::ProviderKind;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SnapshotSource {
    Network,
    Cache,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrafficSnapshot {
    pub account_id: Uuid,
    pub provider: ProviderKind,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub remaining_bytes: u64,
    pub usage_ratio: f64,
    pub remaining_ratio: f64,
    pub reset_day_of_month: Option<u8>,
    pub estimated_next_reset_at: Option<DateTime<Local>>,
    pub fetched_at: DateTime<Utc>,
    pub source: SnapshotSource,
}

pub fn estimated_next_reset_date(today: NaiveDate, reset_day: u8) -> Option<NaiveDate> {
    if !(1..=31).contains(&reset_day) {
        return None;
    }

    let target_is_next_month = today.day() >= u32::from(reset_day);
    let (year, month) = if target_is_next_month {
        next_month(today.year(), today.month())
    } else {
        (today.year(), today.month())
    };

    let day = u32::from(reset_day).min(last_day_of_month(year, month)?);
    NaiveDate::from_ymd_opt(year, month, day)
}

pub fn estimated_next_reset_datetime(
    now: DateTime<Local>,
    reset_day: u8,
) -> Option<DateTime<Local>> {
    let date = estimated_next_reset_date(now.date_naive(), reset_day)?;
    let naive = date.and_hms_opt(0, 0, 0)?;

    match Local.from_local_datetime(&naive) {
        LocalResult::Single(value) => Some(value),
        LocalResult::Ambiguous(earliest, _) => Some(earliest),
        LocalResult::None => None,
    }
}

fn next_month(year: i32, month: u32) -> (i32, u32) {
    if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

fn last_day_of_month(year: i32, month: u32) -> Option<u32> {
    let (next_year, next_month) = next_month(year, month);
    let first_day_next_month = NaiveDate::from_ymd_opt(next_year, next_month, 1)?;
    Some(first_day_next_month.pred_opt()?.day())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_current_month_when_today_is_before_reset_day() {
        assert_eq!(
            estimated_next_reset_date(date(2026, 7, 5), 6),
            Some(date(2026, 7, 6))
        );
    }

    #[test]
    fn uses_next_month_when_today_equals_reset_day() {
        assert_eq!(
            estimated_next_reset_date(date(2026, 7, 6), 6),
            Some(date(2026, 8, 6))
        );
    }

    #[test]
    fn uses_next_month_when_today_is_after_reset_day() {
        assert_eq!(
            estimated_next_reset_date(date(2026, 7, 19), 6),
            Some(date(2026, 8, 6))
        );
    }

    #[test]
    fn clamps_to_february_last_day_in_leap_year() {
        assert_eq!(
            estimated_next_reset_date(date(2028, 1, 31), 31),
            Some(date(2028, 2, 29))
        );
    }

    #[test]
    fn clamps_to_february_last_day_in_non_leap_year() {
        assert_eq!(
            estimated_next_reset_date(date(2027, 1, 31), 31),
            Some(date(2027, 2, 28))
        );
    }

    #[test]
    fn clamps_to_thirty_day_month() {
        assert_eq!(
            estimated_next_reset_date(date(2026, 3, 31), 31),
            Some(date(2026, 4, 30))
        );
    }

    #[test]
    fn supports_thirtieth_day() {
        assert_eq!(
            estimated_next_reset_date(date(2026, 4, 1), 30),
            Some(date(2026, 4, 30))
        );
    }

    #[test]
    fn supports_cross_year_reset() {
        assert_eq!(
            estimated_next_reset_date(date(2026, 12, 31), 6),
            Some(date(2027, 1, 6))
        );
    }

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        match NaiveDate::from_ymd_opt(year, month, day) {
            Some(date) => date,
            None => panic!("invalid test date"),
        }
    }
}
