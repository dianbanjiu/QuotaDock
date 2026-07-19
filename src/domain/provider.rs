use async_trait::async_trait;
use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::domain::{SubscriptionAccount, TrafficSnapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    JustMySocks,
}

#[derive(Debug, Clone)]
pub enum AccountQueryState {
    NeverFetched,
    Loading,
    Available(TrafficSnapshot),
    Stale {
        snapshot: TrafficSnapshot,
        last_error: String,
    },
    Failed {
        error: String,
    },
}

#[derive(Clone)]
pub enum ProviderCredential {
    JustMySocks { query_url: SecretString },
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProviderError {
    #[error("查询地址无效")]
    InvalidUrl,

    #[error("网络连接失败")]
    Connection,

    #[error("请求超时")]
    Timeout,

    #[error("服务端返回 HTTP {0}")]
    HttpStatus(u16),

    #[error("响应格式无效")]
    InvalidResponse,

    #[error("响应字段缺失")]
    MissingField,

    #[error("流量数据无效")]
    InvalidTrafficData,

    #[error("重置日期无效")]
    InvalidResetDay,

    #[error("响应体过大")]
    ResponseTooLarge,

    #[error("服务商不受支持: {0:?}")]
    UnsupportedProvider(ProviderKind),
}

#[async_trait]
pub trait SubscriptionProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    async fn validate(&self, credential: &ProviderCredential) -> Result<(), ProviderError>;

    async fn fetch_traffic(
        &self,
        account: &SubscriptionAccount,
        credential: &ProviderCredential,
    ) -> Result<TrafficSnapshot, ProviderError>;
}
