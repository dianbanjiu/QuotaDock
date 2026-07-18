use thiserror::Error;

use crate::infrastructure::windows::single_instance::SingleInstanceError;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Slint platform error: {0}")]
    SlintPlatform(#[from] slint::PlatformError),

    #[error("Slint event loop error: {0}")]
    SlintEventLoop(#[from] slint::EventLoopError),

    #[error("single instance error: {0}")]
    SingleInstance(#[from] SingleInstanceError),
}
