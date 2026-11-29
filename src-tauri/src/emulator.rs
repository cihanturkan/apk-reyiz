use serde::Serialize;
use std::fs;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

use crate::adb;
use crate::config::AppConfig;
use crate::paths;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EmulatorPhase {
    NeedsSetup,
    Stopped,
    Starting,
    Booting,
    Ready,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorStatus {
    pub phase: EmulatorPhase,
    pub message: String,
    pub avd_name: String,
    pub pid: Option<u32>,
    pub has_snapshot: bool,
}

pub struct EmulatorManager {
    child: Mutex<Option<Child>>,
    phase: Mutex<EmulatorPhase>,
    message: Mutex<String>,
}

impl EmulatorManager {
    pub fn new() -> Self {
        Self {
            child: Mutex::new(None),
            phase: Mutex::new(EmulatorPhase::Stopped),
            message: Mutex::new(String::new()),
        }
    }

    fn set_phase(&self, phase: EmulatorPhase, message: impl Into<String>) {
        *self.phase.lock().unwrap() = phase;
        *self.message.lock().unwrap() = message.into();
    }

    pub fn status(&self) -> EmulatorStatus {
        let config = AppConfig::load();
        let sdk = crate::sdk::get_status();
        let mut phase = self.phase.lock().unwrap().clone();
        let message = self.message.lock().unwrap().clone();

        let child_alive = {
            let mut guard = self.child.lock().unwrap();
            if let Some(child) = guard.as_mut() {
                match child.try_wait() {
                    Ok(Some(_)) => {
                        *guard = None;
                        false
                    }
                    Ok(None) => true,
                    Err(_) => false,
                }
            } else {
                false
            }
        };

        if !sdk.setup_complete {
            phase = EmulatorPhase::NeedsSetup;
        } else if adb::is_online() {
            phase = EmulatorPhase::Ready;
        } else if !child_alive
            && matches!(
                phase,
                EmulatorPhase::Ready | EmulatorPhase::Booting | EmulatorPhase::Starting
            )
        {
            phase = EmulatorPhase::Stopped;
        }

        EmulatorStatus {
            phase,
            message,
            pid: self.child.lock().unwrap().as_ref().map(|c| c.id()),
            has_snapshot: snapshot_exists(&config.avd_name, &config.snapshot_name),
            avd_name: config.avd_name,
        }
    }

    pub fn start(&self, app: &AppHandle) -> Result<EmulatorStatus, String> {
        let sdk = crate::sdk::get_status();
        if !sdk.setup_complete {
            self.set_phase(
                EmulatorPhase::NeedsSetup,
                "Önce SDK kurulumunu tamamlayın",
            );
            return Err("SDK kurulumu tamamlanmamış".into());
        }

        if adb::is_online() {
            self.set_phase(EmulatorPhase::Ready, "Emülatör zaten çalışıyor");
            emit_status(app, &self.status());
            return Ok(self.status());
        }

        {
            let guard = self.child.lock().unwrap();
            if guard.is_some() {
                self.set_phase(EmulatorPhase::Starting, "Emülatör zaten başlatılıyor");
                return Ok(self.status());
            }
        }

        let config = AppConfig::load();
        let emulator = paths::emulator_bin();
        if !emulator.exists() {
            return Err("emulator ikilisi bulunamadı".into());
        }

        self.set_phase(EmulatorPhase::Starting, "Emülatör başlatılıyor…");
        emit_status(app, &self.status());

        let log_path = paths::data_root().join("logs").join("emulator.log");
        let log_file = fs::File::create(&log_path).map_err(|e| e.to_string())?;
        let log_err = log_file.try_clone().map_err(|e| e.to_string())?;

        let mut cmd = Command::new(&emulator);
        cmd.arg("-avd").arg(&config.avd_name);
        cmd.arg("-netdelay").arg("none");
        cmd.arg("-netspeed").arg("full");
        // 4 çekirdekli / 8GB host için dengeli ayar
        cmd.arg("-gpu").arg("host");
        cmd.arg("-accel").arg("on");
        cmd.arg("-memory").arg("1536");
        cmd.arg("-cores").arg("2");
        cmd.arg("-no-boot-anim");
        cmd.arg("-no-metrics");
        cmd.arg("-audio").arg("pa");
        cmd.arg("-feature").arg("-Vulkan,-Wifi,-Camera");
        if snapshot_exists(&config.avd_name, &config.snapshot_name) {
            cmd.arg("-snapshot").arg(&config.snapshot_name);
        } else {
            cmd.arg("-no-snapshot-load");
        }
        cmd.env("ANDROID_HOME", paths::sdk_root());
        cmd.env("ANDROID_SDK_ROOT", paths::sdk_root());
        cmd.env("ANDROID_AVD_HOME", paths::avd_home());
        cmd.env("QEMU_AUDIO_DRV", "pa");
        cmd.env("SDL_AUDIODRIVER", "pulse");
        cmd.env("PULSE_LATENCY_MSEC", "200");
        cmd.env("QEMU_AUDIO_TIMER_PERIOD", "20");
        cmd.env("QEMU_PA_SAMPLES", "4096");
        cmd.env("ANDROID_EMU_VK_DISABLE", "1");
        if let Some(java_home) = paths::java_home() {
            cmd.env("JAVA_HOME", java_home);
        }
        cmd.stdout(Stdio::from(log_file));
        cmd.stderr(Stdio::from(log_err));

        let child = cmd
            .spawn()
            .map_err(|e| format!("Emülatör başlatılamadı: {e}"))?;

        *self.child.lock().unwrap() = Some(child);
        self.set_phase(EmulatorPhase::Booting, "Android açılıyor…");
        emit_status(app, &self.status());
        spawn_side_panel();

        let app2 = app.clone();
        std::thread::spawn(move || {
            let manager = app2.state::<EmulatorManager>();
            match adb::wait_for_boot(Duration::from_secs(180)) {
                Ok(()) => {
                    let _ = adb::apply_fast_profile();
                    let config = AppConfig::load();
                    if !snapshot_exists(&config.avd_name, &config.snapshot_name) {
                        let _ = save_snapshot(&config.snapshot_name);
                    }
                    manager.set_phase(EmulatorPhase::Ready, "Emülatör hazır");
                }
                Err(e) => {
                    manager.set_phase(EmulatorPhase::Error, e);
                }
            }
            emit_status(&app2, &manager.status());
        });

        Ok(self.status())
    }

    pub fn stop(&self, app: &AppHandle) -> Result<EmulatorStatus, String> {
        self.set_phase(EmulatorPhase::Stopping, "Emülatör kapatılıyor…");
        emit_status(app, &self.status());

        let _ = adb::emu_kill();

        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }

        let config = AppConfig::load();
        let _ = Command::new("pkill")
            .args(["-f", &format!("qemu-system.*{}", config.avd_name)])
            .output();

        std::thread::sleep(Duration::from_millis(500));
        self.set_phase(EmulatorPhase::Stopped, "Emülatör kapalı");
        emit_status(app, &self.status());
        Ok(self.status())
    }
}

const SIDEPANEL_PY: &str = include_str!("../../scripts/window-sidepanel.py");

fn sidepanel_script() -> std::path::PathBuf {
    let path = paths::data_root().join("window-sidepanel.py");
    let _ = fs::write(&path, SIDEPANEL_PY);
    path
}

pub fn install_side_panel_script() {
    let _ = sidepanel_script();
}

pub fn spawn_side_panel() {
    let script = sidepanel_script();
    let running = Command::new("pgrep")
        .args(["-f", "python3.*window-sidepanel.py"])
        .output()
        .map(|o| o.status.success() && !o.stdout.is_empty())
        .unwrap_or(false);
    if running {
        return;
    }
    let _ = Command::new("python3")
        .arg(&script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn set_window_mode(mode: &str) -> Result<String, String> {
    let mode = match mode {
        "fullscreen" | "maximize" | "window" => mode,
        _ => return Err("Geçersiz pencere kipi".into()),
    };
    spawn_side_panel();
    let output = Command::new("python3")
        .arg(sidepanel_script())
        .arg(mode)
        .output()
        .map_err(|e| format!("Yan menü çalışmadı: {e}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn emit_status(app: &AppHandle, status: &EmulatorStatus) {
    let _ = app.emit("emulator-status", status);
}

fn snapshot_exists(avd_name: &str, snapshot: &str) -> bool {
    paths::avd_home()
        .join(format!("{avd_name}.avd"))
        .join("snapshots")
        .join(snapshot)
        .exists()
}

fn save_snapshot(name: &str) -> Result<(), String> {
    let mut cmd = Command::new(paths::platform_tools_adb());
    cmd.args(["emu", "avd", "snapshot", "save", name]);
    let output = cmd.output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    Ok(())
}
