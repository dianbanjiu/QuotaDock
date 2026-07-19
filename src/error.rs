use thiserror::Error;

use crate::infrastructure::paths::PathError;
use crate::infrastructure::windows::single_instance::SingleInstanceError;
use crate::services::ServiceError;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Slint platform error: {0}")]
    SlintPlatform(#[from] slint::PlatformError),

    #[error("Slint event loop error: {0}")]
    SlintEventLoop(#[from] slint::EventLoopError),

    #[error("single instance error: {0}")]
    SingleInstance(#[from] SingleInstanceError),

    #[error("service error: {0}")]
    Service(#[from] ServiceError),

    #[error("path error: {0}")]
    Path(#[from] PathError),
}
