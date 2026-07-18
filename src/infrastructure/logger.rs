use tracing_subscriber::EnvFilter;

pub fn init() {
    let default_directive = if cfg!(debug_assertions) {
        "quota_dock=debug,info"
    } else {
        "quota_dock=info,warn"
    };

    let filter = match EnvFilter::try_from_default_env() {
        Ok(filter) => filter,
        Err(_) => EnvFilter::new(default_directive),
    };

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}
