use std::env;
use std::path::{Path, PathBuf};

use thiserror::Error;

const APP_DIR_NAME: &str = "QuotaTray";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    config_dir: PathBuf,
    cache_dir: PathBuf,
    logs_dir: PathBuf,
}

#[derive(Debug, Error)]
pub enum PathError {
    #[error("environment variable {0} is not set")]
    MissingEnvironment(&'static str),
}

impl AppPaths {
    pub fn from_env() -> Result<Self, PathError> {
        let app_data = env_path("APPDATA")?;
        let local_app_data = env_path("LOCALAPPDATA")?;

        Ok(Self::from_roots(app_data, local_app_data))
    }

    pub fn from_roots(config_root: impl AsRef<Path>, local_root: impl AsRef<Path>) -> Self {
        let config_dir = config_root.as_ref().join(APP_DIR_NAME);
        let local_dir = local_root.as_ref().join(APP_DIR_NAME);

        Self {
            config_dir,
            cache_dir: local_dir.clone(),
            logs_dir: local_dir.join("logs"),
        }
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn cache_file(&self) -> PathBuf {
        self.cache_dir.join("cache.json")
    }

    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }
}

fn env_path(name: &'static str) -> Result<PathBuf, PathError> {
    env::var_os(name)
        .map(PathBuf::from)
        .ok_or(PathError::MissingEnvironment(name))
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn builds_expected_paths_from_roots() {
        let roaming = TempDir::new().expect("roaming dir");
        let local = TempDir::new().expect("local dir");

        let paths = AppPaths::from_roots(roaming.path(), local.path());

        assert_eq!(paths.config_dir(), &roaming.path().join("QuotaTray"));
        assert_eq!(
            paths.config_file(),
            roaming.path().join("QuotaTray").join("config.json")
        );
        assert_eq!(paths.cache_dir(), &local.path().join("QuotaTray"));
        assert_eq!(
            paths.cache_file(),
            local.path().join("QuotaTray").join("cache.json")
        );
        assert_eq!(
            paths.logs_dir(),
            &local.path().join("QuotaTray").join("logs")
        );
    }
}
