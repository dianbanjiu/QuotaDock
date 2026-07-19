use std::sync::Mutex;

use thiserror::Error;

use crate::infrastructure::windows::autostart::{AutoStartError, AutoStartManager};

#[derive(Debug, Error)]
pub enum StartupError {
    #[error("startup integration failed: {0}")]
    Integration(#[from] AutoStartError),

    #[error("startup state lock is poisoned")]
    LockPoisoned,
}

pub trait StartupIntegration: Send + Sync {
    fn is_enabled(&self) -> Result<bool, StartupError>;
    fn set_enabled(&self, enabled: bool) -> Result<(), StartupError>;
    fn reconcile(&self, desired_enabled: bool) -> Result<bool, StartupError>;
}

pub struct WindowsStartupIntegration {
    manager: AutoStartManager,
}

impl WindowsStartupIntegration {
    pub fn new() -> Result<Self, StartupError> {
        Ok(Self {
            manager: AutoStartManager::for_current_exe()?,
        })
    }
}

impl StartupIntegration for WindowsStartupIntegration {
    fn is_enabled(&self) -> Result<bool, StartupError> {
        Ok(self.manager.is_enabled()?)
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), StartupError> {
        Ok(self.manager.set_enabled(enabled)?)
    }

    fn reconcile(&self, desired_enabled: bool) -> Result<bool, StartupError> {
        Ok(self.manager.reconcile(desired_enabled)?)
    }
}

#[derive(Default)]
pub struct MemoryStartupIntegration {
    enabled: Mutex<bool>,
}

impl StartupIntegration for MemoryStartupIntegration {
    fn is_enabled(&self) -> Result<bool, StartupError> {
        self.enabled
            .lock()
            .map(|enabled| *enabled)
            .map_err(|_| StartupError::LockPoisoned)
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), StartupError> {
        *self
            .enabled
            .lock()
            .map_err(|_| StartupError::LockPoisoned)? = enabled;
        Ok(())
    }

    fn reconcile(&self, desired_enabled: bool) -> Result<bool, StartupError> {
        if desired_enabled {
            self.set_enabled(true)?;
            Ok(true)
        } else {
            self.is_enabled()
        }
    }
}
