#[cfg(windows)]
mod platform {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    use thiserror::Error;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WIN32_ERROR,
    };
    use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex};
    use windows::core::PCWSTR;

    #[derive(Debug, Error)]
    pub enum SingleInstanceError {
        #[error("mutex name cannot contain embedded null bytes")]
        InvalidMutexName,

        #[error("failed to create application mutex: {0}")]
        CreateMutex(#[source] windows::core::Error),

        #[error("failed to close application mutex handle: {0}")]
        CloseHandle(#[source] windows::core::Error),
    }

    pub enum InstanceState {
        Primary(SingleInstanceGuard),
        Secondary(SecondaryInstance),
    }

    pub struct SingleInstance;

    pub struct SingleInstanceGuard {
        handle: HANDLE,
    }

    pub struct SecondaryInstance;

    impl SingleInstance {
        pub fn acquire(name: &str) -> Result<InstanceState, SingleInstanceError> {
            let name = wide_null(name)?;
            let handle = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }
                .map_err(SingleInstanceError::CreateMutex)?;

            let last_error = unsafe { GetLastError() };
            if last_error == WIN32_ERROR(ERROR_ALREADY_EXISTS.0) {
                unsafe { CloseHandle(handle) }.map_err(SingleInstanceError::CloseHandle)?;
                return Ok(InstanceState::Secondary(SecondaryInstance));
            }

            Ok(InstanceState::Primary(SingleInstanceGuard { handle }))
        }
    }

    impl SecondaryInstance {
        pub fn activate_primary(&self) -> Result<(), SingleInstanceError> {
            tracing::debug!("primary instance activation is reserved for a later phase");
            Ok(())
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if let Err(error) = unsafe { ReleaseMutex(self.handle) } {
                tracing::warn!(?error, "failed to release single-instance mutex");
            }

            if let Err(error) = unsafe { CloseHandle(self.handle) } {
                tracing::warn!(?error, "failed to close single-instance mutex handle");
            }
        }
    }

    fn wide_null(value: &str) -> Result<Vec<u16>, SingleInstanceError> {
        if value.contains('\0') {
            return Err(SingleInstanceError::InvalidMutexName);
        }

        Ok(OsStr::new(value).encode_wide().chain([0]).collect())
    }

    #[cfg(test)]
    mod tests {
        use std::time::{SystemTime, UNIX_EPOCH};

        use super::*;

        #[test]
        fn detects_existing_instance() -> Result<(), Box<dyn std::error::Error>> {
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let name = format!("Local\\QuotaDock.Test.{}.{}", std::process::id(), nanos);

            let first = SingleInstance::acquire(&name)?;
            assert!(matches!(first, InstanceState::Primary(_)));

            let second = SingleInstance::acquire(&name)?;
            assert!(matches!(second, InstanceState::Secondary(_)));

            drop(first);

            let third = SingleInstance::acquire(&name)?;
            assert!(matches!(third, InstanceState::Primary(_)));

            Ok(())
        }

        #[test]
        fn rejects_embedded_null_in_mutex_name() {
            match SingleInstance::acquire("Local\\QuotaDock\0Invalid") {
                Err(SingleInstanceError::InvalidMutexName) => {}
                Err(error) => panic!("unexpected error: {error}"),
                Ok(_) => panic!("embedded null should be rejected before calling Win32"),
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use thiserror::Error;

    #[derive(Debug, Error)]
    pub enum SingleInstanceError {
        #[error("single instance support is only implemented on Windows")]
        UnsupportedPlatform,
    }

    pub enum InstanceState {
        Primary(SingleInstanceGuard),
        Secondary(SecondaryInstance),
    }

    pub struct SingleInstance;

    pub struct SingleInstanceGuard;

    pub struct SecondaryInstance;

    impl SingleInstance {
        pub fn acquire(_name: &str) -> Result<InstanceState, SingleInstanceError> {
            Ok(InstanceState::Primary(SingleInstanceGuard))
        }
    }

    impl SecondaryInstance {
        pub fn activate_primary(&self) -> Result<(), SingleInstanceError> {
            Ok(())
        }
    }
}

pub use platform::*;
