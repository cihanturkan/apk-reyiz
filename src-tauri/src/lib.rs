mod adb;
mod config;
mod desktop;
mod download;
mod emulator;
mod paths;
mod preflight;
mod sdk;

use emulator::{EmulatorManager, EmulatorStatus};
use preflight::PreflightReport;
use sdk::SdkStatus;
use tauri::{Emitter, Manager};

#[tauri::command]
fn get_sdk_status() -> SdkStatus {
    sdk::get_status()
}

#[tauri::command]
fn get_preflight() -> PreflightReport {
    preflight::check()
}

#[tauri::command]
fn run_setup(app: tauri::AppHandle) -> Result<(), String> {
    std::thread::spawn(move || {
        match sdk::ensure_ready(&app) {
            Ok(status) => {
                let _ = app.emit("setup-finished", status);
            }
            Err(error) => {
                let _ = app.emit("setup-error", error);
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn get_emulator_status(state: tauri::State<'_, EmulatorManager>) -> EmulatorStatus {
    state.status()
}

#[tauri::command]
fn start_emulator(
    app: tauri::AppHandle,
    state: tauri::State<'_, EmulatorManager>,
) -> Result<EmulatorStatus, String> {
    state.start(&app)
}

#[tauri::command]
fn apply_tablet_display() -> Result<(), String> {
    adb::apply_tablet_profile()
}

#[tauri::command]
fn set_emulator_window_mode(mode: String) -> Result<String, String> {
    emulator::set_window_mode(&mode)
}

#[tauri::command]
fn stop_emulator(
    app: tauri::AppHandle,
    state: tauri::State<'_, EmulatorManager>,
) -> Result<EmulatorStatus, String> {
    state.stop(&app)
}

#[tauri::command]
fn install_apk(path: String) -> Result<String, String> {
    adb::install_apk(&path)
}

#[tauri::command]
fn uninstall_package(package_name: String) -> Result<String, String> {
    adb::uninstall_package(&package_name)
}

#[tauri::command]
fn list_packages() -> Result<Vec<adb::InstalledApp>, String> {
    adb::list_third_party_packages()
}

#[tauri::command]
fn launch_package(package_name: String) -> Result<String, String> {
    adb::launch_package(&package_name)
}

#[tauri::command]
fn install_desktop_shortcut() -> Result<String, String> {
    desktop::install_desktop_entry(None)
}

#[tauri::command]
fn get_config() -> config::AppConfig {
    config::AppConfig::load()
}

#[tauri::command]
fn set_auto_start(enabled: bool) -> Result<config::AppConfig, String> {
    let mut cfg = config::AppConfig::load();
    cfg.auto_start_emulator = enabled;
    cfg.save()?;
    Ok(cfg)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = paths::ensure_dirs();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(EmulatorManager::new())
        .invoke_handler(tauri::generate_handler![
            get_sdk_status,
            get_preflight,
            run_setup,
            get_emulator_status,
            start_emulator,
            apply_tablet_display,
            set_emulator_window_mode,
            stop_emulator,
            install_apk,
            uninstall_package,
            list_packages,
            launch_package,
            install_desktop_shortcut,
            get_config,
            set_auto_start,
        ])
        .setup(|app| {
            let _ = desktop::install_runtime_helpers();
            let handle = app.handle().clone();
            let config = config::AppConfig::load();
            let sdk = sdk::get_status();
            let report = preflight::check();

            if config.auto_start_emulator && sdk.setup_complete && report.can_run_emulator {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    let manager = handle.state::<EmulatorManager>();
                    let _ = manager.start(&handle);
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
