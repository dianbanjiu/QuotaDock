#[cfg(windows)]
mod platform {
    use std::path::{Path, PathBuf};

    use thiserror::Error;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, NO_ERROR, WIN32_ERROR};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::core::{PCWSTR, PWSTR};

    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "QuotaDock";
    const BACKGROUND_ARG: &str = "--background";

    #[derive(Debug, Error)]
    pub enum AutoStartError {
        #[error("startup registry value contains embedded null bytes")]
        InvalidRegistryValue,

        #[error("failed to resolve current executable: {0}")]
        CurrentExe(#[source] std::io::Error),

        #[error("Windows registry operation failed: {0}")]
        Registry(#[source] std::io::Error),
    }

    #[derive(Debug, Clone)]
    pub struct AutoStartManager {
        exe_path: PathBuf,
    }

    impl AutoStartManager {
        pub fn for_current_exe() -> Result<Self, AutoStartError> {
            Ok(Self {
                exe_path: std::env::current_exe().map_err(AutoStartError::CurrentExe)?,
            })
        }

        #[cfg(test)]
        pub fn for_exe_path(exe_path: PathBuf) -> Self {
            Self { exe_path }
        }

        pub fn is_enabled(&self) -> Result<bool, AutoStartError> {
            Ok(read_run_value()?.is_some())
        }

        pub fn set_enabled(&self, enabled: bool) -> Result<(), AutoStartError> {
            if enabled {
                write_run_value(&startup_command(&self.exe_path))?;
            } else {
                delete_run_value()?;
            }
            Ok(())
        }

        pub fn reconcile(&self, desired_enabled: bool) -> Result<bool, AutoStartError> {
            if desired_enabled || self.is_enabled()? {
                self.set_enabled(true)?;
                Ok(true)
            } else {
                Ok(false)
            }
        }
    }

    pub fn startup_command(exe_path: &Path) -> String {
        format!("\"{}\" {BACKGROUND_ARG}", exe_path.display())
    }

    fn read_run_value() -> Result<Option<String>, AutoStartError> {
        let key = match open_run_key(KEY_QUERY_VALUE) {
            Ok(key) => key,
            Err(error) if is_not_found(&error) => return Ok(None),
            Err(error) => return Err(error),
        };
        let value_name = wide_null(VALUE_NAME)?;

        let mut value_type = REG_SZ;
        let mut byte_len = 0_u32;
        let query_size = unsafe {
            RegQueryValueExW(
                key.raw(),
                PCWSTR(value_name.as_ptr()),
                None,
                Some(&mut value_type),
                None,
                Some(&mut byte_len),
            )
        };

        if query_size != NO_ERROR {
            drop(key);
            if query_size == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            return Err(registry_error(query_size));
        }

        if byte_len == 0 {
            return Ok(Some(String::new()));
        }

        let mut buffer = vec![0_u8; byte_len as usize];
        registry_result(unsafe {
            RegQueryValueExW(
                key.raw(),
                PCWSTR(value_name.as_ptr()),
                None,
                Some(&mut value_type),
                Some(buffer.as_mut_ptr()),
                Some(&mut byte_len),
            )
        })?;

        let u16_len = byte_len as usize / 2;
        let words = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u16>(), u16_len) };
        let trimmed = words
            .split_last()
            .map(|(last, rest)| if *last == 0 { rest } else { words })
            .unwrap_or(words);
        Ok(Some(String::from_utf16_lossy(trimmed)))
    }

    fn write_run_value(value: &str) -> Result<(), AutoStartError> {
        let key = create_run_key()?;
        let value_name = wide_null(VALUE_NAME)?;
        let value = wide_null(value)?;
        let bytes =
            unsafe { std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), value.len() * 2) };

        registry_result(unsafe {
            RegSetValueExW(
                key.raw(),
                PCWSTR(value_name.as_ptr()),
                None,
                REG_SZ,
                Some(bytes),
            )
        })
    }

    fn delete_run_value() -> Result<(), AutoStartError> {
        let key = match open_run_key(KEY_SET_VALUE) {
            Ok(key) => key,
            Err(error) if is_not_found(&error) => return Ok(()),
            Err(error) => return Err(error),
        };
        let value_name = wide_null(VALUE_NAME)?;

        let result = unsafe { RegDeleteValueW(key.raw(), PCWSTR(value_name.as_ptr())) };
        if result == NO_ERROR || result == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(registry_error(result))
        }
    }

    fn create_run_key() -> Result<RegistryKey, AutoStartError> {
        let subkey = wide_null(RUN_KEY)?;
        let mut key = HKEY::default();
        registry_result(unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                None,
                PWSTR::null(),
                Default::default(),
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
        })?;
        Ok(RegistryKey(key))
    }

    fn open_run_key(
        access: windows::Win32::System::Registry::REG_SAM_FLAGS,
    ) -> Result<RegistryKey, AutoStartError> {
        let subkey = wide_null(RUN_KEY)?;
        let mut key = HKEY::default();
        registry_result(unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                None,
                access,
                &mut key,
            )
        })?;
        Ok(RegistryKey(key))
    }

    fn is_not_found(error: &AutoStartError) -> bool {
        match error {
            AutoStartError::Registry(error) => {
                error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.0 as i32)
            }
            _ => false,
        }
    }

    fn registry_result(error: WIN32_ERROR) -> Result<(), AutoStartError> {
        if error == NO_ERROR {
            Ok(())
        } else {
            Err(registry_error(error))
        }
    }

    fn registry_error(error: WIN32_ERROR) -> AutoStartError {
        AutoStartError::Registry(std::io::Error::from_raw_os_error(error.0 as i32))
    }

    fn wide_null(value: &str) -> Result<Vec<u16>, AutoStartError> {
        if value.contains('\0') {
            return Err(AutoStartError::InvalidRegistryValue);
        }

        Ok(value.encode_utf16().chain([0]).collect())
    }

    struct RegistryKey(HKEY);

    impl RegistryKey {
        fn raw(&self) -> HKEY {
            self.0
        }
    }

    impl Drop for RegistryKey {
        fn drop(&mut self) {
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn startup_command_quotes_executable_and_adds_background_argument() {
            let command =
                startup_command(Path::new("C:\\Program Files\\QuotaDock\\quota-dock.exe"));

            assert_eq!(
                command,
                "\"C:\\Program Files\\QuotaDock\\quota-dock.exe\" --background"
            );
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use std::path::{Path, PathBuf};

    use thiserror::Error;

    #[derive(Debug, Error)]
    pub enum AutoStartError {
        #[error("startup integration is only implemented on Windows")]
        UnsupportedPlatform,
    }

    #[derive(Debug, Clone)]
    pub struct AutoStartManager;

    impl AutoStartManager {
        pub fn for_current_exe() -> Result<Self, AutoStartError> {
            Ok(Self)
        }

        #[cfg(test)]
        pub fn for_exe_path(_exe_path: PathBuf) -> Self {
            Self
        }

        pub fn is_enabled(&self) -> Result<bool, AutoStartError> {
            Ok(false)
        }

        pub fn set_enabled(&self, _enabled: bool) -> Result<(), AutoStartError> {
            Ok(())
        }

        pub fn reconcile(&self, desired_enabled: bool) -> Result<bool, AutoStartError> {
            Ok(desired_enabled)
        }
    }

    pub fn startup_command(exe_path: &Path) -> String {
        format!("\"{}\" --background", exe_path.display())
    }
}

pub use platform::*;
