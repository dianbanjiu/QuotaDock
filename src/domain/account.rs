use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::ProviderKind;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubscriptionAccount {
    pub id: Uuid,
    pub name: String,
    pub provider: ProviderKind,
    pub enabled: bool,
    pub credential_key: String,
    pub refresh_interval_minutes: Option<u32>,
}
