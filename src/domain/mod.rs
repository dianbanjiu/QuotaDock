//! Domain models and rules for subscription traffic.

pub mod account;
pub mod provider;
pub mod settings;
pub mod traffic;

pub use account::SubscriptionAccount;
pub use provider::{
    AccountQueryState, ProviderCredential, ProviderError, ProviderKind, SubscriptionProvider,
};
pub use settings::{
    GeneralSettings, NotificationSettings, ThemeMode, TrafficAlertLevel, TrafficUnit,
};
pub use traffic::{
    SnapshotSource, TrafficSnapshot, estimated_next_reset_date, estimated_next_reset_datetime,
};
