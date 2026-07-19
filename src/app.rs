use slint::ComponentHandle;
use std::sync::Arc;
use tracing::{error, info};

use crate::error::AppError;
#[cfg(not(windows))]
use crate::infrastructure::credential_store::MemoryCredentialStore;
#[cfg(windows)]
use crate::infrastructure::credential_store::WindowsCredentialStore;
use crate::infrastructure::logger;
use crate::infrastructure::paths::AppPaths;
use crate::infrastructure::windows::single_instance::{InstanceState, SingleInstance};
use crate::presentation::AppController;
use crate::services::ApplicationService;

slint::include_modules!();

const APP_MUTEX_NAME: &str = "Local\\QuotaDock.SingleInstance";

pub fn run() -> Result<(), AppError> {
    if std::env::args().any(|argument| argument == "--purge-user-data") {
        return purge_user_data();
    }

    logger::init();
    let background_start = std::env::args().any(|argument| argument == "--background");

    let instance = SingleInstance::acquire(APP_MUTEX_NAME)?;
    let mut instance_guard = match instance {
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
    let controller = create_controller(&window, &tray)?;

    configure_window(&window, &controller);
    configure_tray(&window, &tray, &controller);
    controller.initialize_ui();

    let controller_clone = controller.clone();
    let _activation_listener = instance_guard.start_activation_listener(move || {
        let controller = controller_clone.clone();
        if let Err(error) = slint::invoke_from_event_loop(move || {
            controller.show_overview();
        }) {
            error!(?error, "failed to queue primary window activation");
        }
    })?;

    if !controller.should_start_hidden(background_start) {
        controller.show_overview();
    }

    tray.show()?;
    info!("tray icon created; entering Slint event loop");
    slint::run_event_loop()?;

    controller.shutdown();
    info!("application event loop exited");
    Ok(())
}

fn purge_user_data() -> Result<(), AppError> {
    #[cfg(windows)]
    let credentials = Arc::new(WindowsCredentialStore::new());
    #[cfg(not(windows))]
    let credentials = Arc::new(MemoryCredentialStore::default());

    ApplicationService::purge_user_data(AppPaths::from_env()?, credentials)?;
    Ok(())
}

fn create_controller(window: &MainWindow, tray: &AppTray) -> Result<AppController, AppError> {
    #[cfg(windows)]
    let credentials = Arc::new(WindowsCredentialStore::new());
    #[cfg(not(windows))]
    let credentials = Arc::new(MemoryCredentialStore::default());

    let service = Arc::new(ApplicationService::from_env(credentials)?);
    Ok(AppController::new(
        service,
        window.as_weak(),
        tray.as_weak(),
    )?)
}

fn configure_window(window: &MainWindow, controller: &AppController) {
    let controller_clone = controller.clone();
    window.window().on_close_requested(move || {
        if controller_clone.should_close_to_tray() {
            info!("main window close requested; hiding to tray");
        } else {
            info!("main window close requested; exiting application");
            controller_clone.shutdown();
            if let Err(error) = slint::quit_event_loop() {
                error!(?error, "failed to request Slint event loop shutdown");
            }
        }
        slint::CloseRequestResponse::HideWindow
    });

    let controller_clone = controller.clone();
    window.on_refresh_account_requested(move |account_id| {
        controller_clone.refresh_account(&account_id);
    });

    let controller_clone = controller.clone();
    window.on_refresh_all_requested(move || {
        controller_clone.refresh_all();
    });

    let controller_clone = controller.clone();
    window.on_add_account_requested(move || {
        controller_clone.show_add_account_entry();
    });

    let controller_clone = controller.clone();
    window.on_view_account_details_requested(move |account_id| {
        controller_clone.show_account_details(&account_id);
    });

    let controller_clone = controller.clone();
    window.on_navigate_overview_requested(move || {
        controller_clone.show_overview();
    });

    let controller_clone = controller.clone();
    window.on_edit_account_requested(move |account_id| {
        controller_clone.show_edit_account_entry(&account_id);
    });

    let controller_clone = controller.clone();
    window.on_test_editor_connection_requested(move || {
        controller_clone.test_editor_connection();
    });

    let controller_clone = controller.clone();
    window.on_save_account_requested(move || {
        controller_clone.save_account_from_editor();
    });

    let controller_clone = controller.clone();
    window.on_test_saved_account_requested(move |account_id| {
        controller_clone.test_saved_account(&account_id);
    });

    let controller_clone = controller.clone();
    window.on_account_enabled_requested(move |account_id, enabled| {
        controller_clone.set_account_enabled(&account_id, enabled);
    });

    let controller_clone = controller.clone();
    window.on_delete_account_requested(move |account_id| {
        controller_clone.delete_account(&account_id);
    });

    let controller_clone = controller.clone();
    window.on_settings_immediate_change_requested(move || {
        controller_clone.apply_settings_from_ui();
    });

    let controller_clone = controller.clone();
    window.on_settings_numeric_change_requested(move || {
        controller_clone.apply_settings_from_ui();
    });
}

fn configure_tray(window: &MainWindow, tray: &AppTray, controller: &AppController) {
    let controller_clone = controller.clone();
    tray.on_open_requested(move || {
        controller_clone.show_overview();
    });

    let window_weak = window.as_weak();
    tray.on_hide_requested(move || {
        hide_window(&window_weak);
    });

    let controller_clone = controller.clone();
    tray.on_settings_requested(move || {
        controller_clone.show_settings();
    });

    let controller_clone = controller.clone();
    tray.on_refresh_requested(move || {
        controller_clone.refresh_now();
    });

    let controller_clone = controller.clone();
    tray.on_toggle_auto_refresh_requested(move || {
        controller_clone.toggle_auto_refresh_pause();
    });

    let controller_clone = controller.clone();
    tray.on_toggle_startup_requested(move || {
        controller_clone.toggle_start_with_windows();
    });

    let controller_clone = controller.clone();
    tray.on_quit_requested(move || {
        info!("quit requested from tray menu");
        controller_clone.shutdown();
        if let Err(error) = slint::quit_event_loop() {
            error!(?error, "failed to request Slint event loop shutdown");
        }
    });
}

fn hide_window(window_weak: &slint::Weak<MainWindow>) {
    let Some(window) = window_weak.upgrade() else {
        return;
    };

    if let Err(error) = window.hide() {
        error!(?error, "failed to hide main window");
    }
}
