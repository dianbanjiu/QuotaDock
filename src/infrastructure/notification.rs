use std::sync::Arc;

use crate::services::alert_service::AlertNotifier;
#[cfg(not(windows))]
use crate::services::alert_service::NoopAlertNotifier;

pub fn build_alert_notifier() -> Arc<dyn AlertNotifier> {
    #[cfg(windows)]
    {
        Arc::new(crate::infrastructure::windows::notification::WindowsToastNotifier::new())
    }

    #[cfg(not(windows))]
    {
        Arc::new(NoopAlertNotifier)
    }
}
