use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
    Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID,
    core::{HSTRING, w},
};

use crate::services::alert_service::{AlertNotification, AlertNotifier, NotificationError};

const APP_ID: &str = "QuotaDock";

pub struct WindowsToastNotifier {
    app_id: HSTRING,
}

impl WindowsToastNotifier {
    pub fn new() -> Self {
        Self {
            app_id: HSTRING::from(APP_ID),
        }
    }
}

impl Default for WindowsToastNotifier {
    fn default() -> Self {
        Self::new()
    }
}

impl AlertNotifier for WindowsToastNotifier {
    fn notify(&self, notification: &AlertNotification) -> Result<(), NotificationError> {
        // Desktop toast notifications require a process AppUserModelID.
        unsafe { SetCurrentProcessExplicitAppUserModelID(w!("QuotaDock")) }
            .map_err(notification_error)?;
        let xml = XmlDocument::new().map_err(notification_error)?;
        xml.LoadXml(&HSTRING::from(toast_xml(notification)))
            .map_err(notification_error)?;
        let toast = ToastNotification::CreateToastNotification(&xml).map_err(notification_error)?;
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&self.app_id)
            .map_err(notification_error)?;
        notifier.Show(&toast).map_err(notification_error)
    }
}

fn toast_xml(notification: &AlertNotification) -> String {
    format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text></binding></visual></toast>"#,
        escape_xml(&notification.title),
        escape_xml(&notification.body)
    )
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn notification_error(error: windows::core::Error) -> NotificationError {
    NotificationError::new(error.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "manual Windows notification smoke test"]
    fn manual_windows_toast_smoke_test() {
        let notifier = WindowsToastNotifier::new();
        notifier
            .notify(&AlertNotification {
                title: "QuotaDock notification test".to_string(),
                body: "Manual Windows notification verification.".to_string(),
            })
            .expect("show toast notification");
    }
}
