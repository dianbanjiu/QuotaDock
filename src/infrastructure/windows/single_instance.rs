#[cfg(windows)]
mod platform {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Arc;
    use std::thread::JoinHandle;

    use thiserror::Error;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0, WIN32_ERROR,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, ReleaseMutex,
        SetEvent, WaitForMultipleObjects,
    };
    use windows::core::PCWSTR;

    #[derive(Debug, Error)]
    pub enum SingleInstanceError {
        #[error("mutex name cannot contain embedded null bytes")]
        InvalidMutexName,

        #[error("failed to create application mutex: {0}")]
        CreateMutex(#[source] windows::core::Error),

        #[error("failed to close application mutex handle: {0}")]
        CloseHandle(#[source] windows::core::Error),

        #[error("failed to create activation event: {0}")]
        CreateActivationEvent(#[source] windows::core::Error),

        #[error("failed to create listener stop event: {0}")]
        CreateStopEvent(#[source] windows::core::Error),

        #[error("activation listener already started")]
        ListenerAlreadyStarted,
    }

    pub enum InstanceState {
        Primary(SingleInstanceGuard),
        Secondary(SecondaryInstance),
    }

    pub struct SingleInstance;

    pub struct SingleInstanceGuard {
        handle: HANDLE,
        activation_event: HANDLE,
        listener_started: bool,
    }

    pub struct SecondaryInstance {
        activation_event_name: String,
    }

    impl SingleInstance {
        pub fn acquire(name: &str) -> Result<InstanceState, SingleInstanceError> {
            let name = wide_null(name)?;
            let mutex_name = string_from_wide_null(&name);
            let activation_event_name = activation_event_name(&mutex_name);
            let event_name = wide_null(&activation_event_name)?;
            let handle = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }
                .map_err(SingleInstanceError::CreateMutex)?;

            let last_error = unsafe { GetLastError() };
            if last_error == WIN32_ERROR(ERROR_ALREADY_EXISTS.0) {
                unsafe { CloseHandle(handle) }.map_err(SingleInstanceError::CloseHandle)?;
                return Ok(InstanceState::Secondary(SecondaryInstance {
                    activation_event_name,
                }));
            }

            let activation_event =
                match unsafe { CreateEventW(None, false, false, PCWSTR(event_name.as_ptr())) } {
                    Ok(event) => event,
                    Err(error) => {
                        unsafe { CloseHandle(handle) }.map_err(SingleInstanceError::CloseHandle)?;
                        return Err(SingleInstanceError::CreateActivationEvent(error));
                    }
                };

            Ok(InstanceState::Primary(SingleInstanceGuard {
                handle,
                activation_event,
                listener_started: false,
            }))
        }
    }

    impl SecondaryInstance {
        pub fn activate_primary(&self) -> Result<(), SingleInstanceError> {
            let event_name = wide_null(&self.activation_event_name)?;
            let event =
                match unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(event_name.as_ptr())) }
                {
                    Ok(event) => event,
                    Err(error) => {
                        tracing::warn!(?error, "primary activation event was not available");
                        return Ok(());
                    }
                };

            if let Err(error) = unsafe { SetEvent(event) } {
                tracing::warn!(?error, "failed to signal primary activation event");
            }
            unsafe { CloseHandle(event) }.map_err(SingleInstanceError::CloseHandle)?;
            Ok(())
        }
    }

    impl SingleInstanceGuard {
        pub fn start_activation_listener<F>(
            &mut self,
            on_activate: F,
        ) -> Result<ActivationListener, SingleInstanceError>
        where
            F: Fn() + Send + Sync + 'static,
        {
            if self.listener_started {
                return Err(SingleInstanceError::ListenerAlreadyStarted);
            }

            let stop_event = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
                .map_err(SingleInstanceError::CreateStopEvent)?;
            let activation_event_raw = self.activation_event.0 as usize;
            let stop_event_raw = stop_event.0 as usize;
            let callback = Arc::new(on_activate);
            let worker = std::thread::spawn(move || {
                let activation_event = HANDLE(activation_event_raw as *mut _);
                let stop_event = HANDLE(stop_event_raw as *mut _);
                let handles = [activation_event, stop_event];
                loop {
                    let wait_result = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                    if wait_result.0 == WAIT_OBJECT_0.0 {
                        callback();
                    } else if wait_result.0 == WAIT_OBJECT_0.0 + 1 {
                        break;
                    } else {
                        tracing::warn!(
                            ?wait_result,
                            "activation listener stopped after wait error"
                        );
                        break;
                    }
                }
            });
            self.listener_started = true;

            Ok(ActivationListener {
                stop_event,
                worker: Some(worker),
            })
        }
    }

    pub struct ActivationListener {
        stop_event: HANDLE,
        worker: Option<JoinHandle<()>>,
    }

    impl Drop for ActivationListener {
        fn drop(&mut self) {
            if let Err(error) = unsafe { SetEvent(self.stop_event) } {
                tracing::warn!(?error, "failed to stop activation listener");
            }

            if let Some(worker) = self.worker.take()
                && worker.join().is_err()
            {
                tracing::warn!("activation listener thread panicked while stopping");
            }

            if let Err(error) = unsafe { CloseHandle(self.stop_event) } {
                tracing::warn!(?error, "failed to close activation listener stop event");
            }
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if let Err(error) = unsafe { ReleaseMutex(self.handle) } {
                tracing::warn!(?error, "failed to release single-instance mutex");
            }

            if let Err(error) = unsafe { CloseHandle(self.activation_event) } {
                tracing::warn!(?error, "failed to close activation event handle");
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

    fn activation_event_name(mutex_name: &str) -> String {
        format!("{mutex_name}.Activate")
    }

    fn string_from_wide_null(value: &[u16]) -> String {
        let trimmed = value
            .split_last()
            .map(|(last, rest)| if *last == 0 { rest } else { value })
            .unwrap_or(value);
        String::from_utf16_lossy(trimmed)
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

    pub struct ActivationListener;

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

    impl SingleInstanceGuard {
        pub fn start_activation_listener<F>(
            &mut self,
            _on_activate: F,
        ) -> Result<ActivationListener, SingleInstanceError>
        where
            F: Fn() + Send + Sync + 'static,
        {
            Ok(ActivationListener)
        }
    }
}

pub use platform::*;
