use slint::ComponentHandle;
use tracing::{error, info};

use crate::error::AppError;
use crate::infrastructure::logger;
use crate::infrastructure::windows::single_instance::{InstanceState, SingleInstance};

slint::include_modules!();

const APP_MUTEX_NAME: &str = "Local\\QuotaDock.SingleInstance";

pub fn run() -> Result<(), AppError> {
    logger::init();

    let instance = SingleInstance::acquire(APP_MUTEX_NAME)?;
    let _instance_guard = match instance {
        InstanceState::Primary(guard) => {
            info!("primary application instance acquired");
            guard
        }
        InstanceState::Secondary(secondary) => {
            info!("another application instance is already running");
            secondary.activate_primary()?;
            return Ok(());
        }
    };

    let window = MainWindow::new()?;
    let tray = AppTray::new()?;

    configure_window(&window);
    configure_tray(&window, &tray);

    tray.show()?;
    info!("tray icon created; entering Slint event loop");
    slint::run_event_loop()?;

    info!("application event loop exited");
    Ok(())
}

fn configure_window(window: &MainWindow) {
    window.window().on_close_requested(|| {
        info!("main window close requested; hiding to tray");
        slint::CloseRequestResponse::HideWindow
    });

    let window_weak = window.as_weak();
    window.on_hide_requested(move || {
        hide_window(&window_weak);
    });
}

fn configure_tray(window: &MainWindow, tray: &AppTray) {
    let window_weak = window.as_weak();
    tray.on_open_requested(move || {
        show_window(&window_weak);
    });

    let window_weak = window.as_weak();
    tray.on_hide_requested(move || {
        hide_window(&window_weak);
    });

    tray.on_quit_requested(|| {
        info!("quit requested from tray menu");
        if let Err(error) = slint::quit_event_loop() {
            error!(?error, "failed to request Slint event loop shutdown");
        }
    });
}

fn show_window(window_weak: &slint::Weak<MainWindow>) {
    let Some(window) = window_weak.upgrade() else {
        return;
    };

    if let Err(error) = window.show() {
        error!(?error, "failed to show main window");
    }
}

fn hide_window(window_weak: &slint::Weak<MainWindow>) {
    let Some(window) = window_weak.upgrade() else {
        return;
    };

    if let Err(error) = window.hide() {
        error!(?error, "failed to hide main window");
    }
}
