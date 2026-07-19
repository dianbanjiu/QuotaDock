use std::path::Path;

use tracing_subscriber::EnvFilter;

pub fn init() {
    init_with_writer(std::io::stderr);
}

pub fn init_file_logging(
    logs_dir: &Path,
) -> std::io::Result<tracing_appender::non_blocking::WorkerGuard> {
    std::fs::create_dir_all(logs_dir)?;
    let file_appender = tracing_appender::rolling::daily(logs_dir, "quota-dock.log");
    let (writer, guard) = tracing_appender::non_blocking(file_appender);
    init_with_writer(writer);
    Ok(guard)
}

fn init_with_writer<W>(writer: W)
where
    W: for<'writer> tracing_subscriber::fmt::MakeWriter<'writer> + Send + Sync + 'static,
{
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
        .with_writer(writer)
        .try_init();
}
