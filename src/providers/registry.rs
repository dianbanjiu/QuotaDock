use std::collections::HashMap;
use std::sync::Arc;

use crate::domain::{ProviderError, ProviderKind, SubscriptionProvider};

#[derive(Default)]
pub struct ProviderRegistry {
    providers: HashMap<ProviderKind, Arc<dyn SubscriptionProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, provider: Arc<dyn SubscriptionProvider>) {
        self.providers.insert(provider.kind(), provider);
    }

    pub fn get(&self, kind: ProviderKind) -> Result<Arc<dyn SubscriptionProvider>, ProviderError> {
        self.providers
            .get(&kind)
            .cloned()
            .ok_or(ProviderError::UnsupportedProvider(kind))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use uuid::Uuid;

    use super::*;
    use crate::domain::{ProviderCredential, SubscriptionAccount, TrafficSnapshot};

    struct StubProvider;

    #[async_trait]
    impl SubscriptionProvider for StubProvider {
        fn kind(&self) -> ProviderKind {
            ProviderKind::JustMySocks
        }

        async fn validate(&self, _credential: &ProviderCredential) -> Result<(), ProviderError> {
            Ok(())
        }

        async fn fetch_traffic(
            &self,
            _account: &SubscriptionAccount,
            _credential: &ProviderCredential,
        ) -> Result<TrafficSnapshot, ProviderError> {
            Err(ProviderError::InvalidTrafficData)
        }
    }

    #[test]
    fn returns_registered_provider() {
        let mut registry = ProviderRegistry::new();
        registry.register(Arc::new(StubProvider));

        let provider = registry.get(ProviderKind::JustMySocks);

        assert!(provider.is_ok());
    }

    #[test]
    fn returns_error_for_missing_provider() {
        let registry = ProviderRegistry::new();

        assert_eq!(
            registry.get(ProviderKind::JustMySocks).err(),
            Some(ProviderError::UnsupportedProvider(
                ProviderKind::JustMySocks
            ))
        );
    }

    fn _account() -> SubscriptionAccount {
        SubscriptionAccount {
            id: Uuid::new_v4(),
            name: "test".to_string(),
            provider: ProviderKind::JustMySocks,
            enabled: true,
            credential_key: "test".to_string(),
            refresh_interval_minutes: None,
        }
    }
}
