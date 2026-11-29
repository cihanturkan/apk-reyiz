use serde::Serialize;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::paths;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub package_name: String,
}

fn adb_cmd() -> Result<Command, String> {
    let adb = paths::platform_tools_adb();
    if !adb.exists() {
        return Err("adb bulunamadı. Önce kurulumu tamamlayın.".into());
    }
    let mut cmd = Command::new(adb);
    cmd.env("ANDROID_HOME", paths::sdk_root());
    cmd.env("ANDROID_SDK_ROOT", paths::sdk_root());
    cmd.env("ANDROID_AVD_HOME", paths::avd_home());
    Ok(cmd)
}

fn run_adb(args: &[&str]) -> Result<String, String> {
    let mut cmd = adb_cmd()?;
    cmd.args(args);
    let output = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("adb çalıştırılamadı: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        return Err(if stderr.is_empty() {
            format!("adb başarısız: {stdout}")
        } else {
            stderr
        });
    }
    Ok(stdout)
}

pub fn start_server() -> Result<(), String> {
    let _ = run_adb(&["start-server"]);
    Ok(())
}

pub fn devices() -> Result<Vec<String>, String> {
    let out = run_adb(&["devices"])?;
    let mut list = Vec::new();
    for line in out.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(id), Some(state)) = (parts.next(), parts.next()) {
            if state == "device" {
                list.push(id.to_string());
            }
        }
    }
    Ok(list)
}

pub fn wait_for_device(timeout: Duration) -> Result<String, String> {
    start_server()?;
    let start = Instant::now();
    loop {
        if let Ok(devs) = devices() {
            if let Some(id) = devs.first() {
                return Ok(id.clone());
            }
        }
        if start.elapsed() > timeout {
            return Err("Emülatör cihazı zaman aşımına uğradı".into());
        }
        std::thread::sleep(Duration::from_millis(800));
    }
}

pub fn wait_for_boot(timeout: Duration) -> Result<(), String> {
    wait_for_device(timeout)?;
    let start = Instant::now();
    loop {
        let boot = run_adb(&["shell", "getprop", "sys.boot_completed"]).unwrap_or_default();
        if boot.trim() == "1" {
            let pm = run_adb(&["shell", "pm", "path", "android"]).unwrap_or_default();
            if pm.contains("package:") {
                return Ok(());
            }
        }
        if start.elapsed() > timeout {
            return Err("Emülatör boot tamamlanmadı (zaman aşımı)".into());
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
}

pub fn install_apk(path: &str) -> Result<String, String> {
    if !std::path::Path::new(path).exists() {
        return Err(format!("APK bulunamadı: {path}"));
    }
    if !path.to_lowercase().ends_with(".apk") {
        return Err("Yalnızca .apk dosyaları kurulabilir".into());
    }
    wait_for_boot(Duration::from_secs(120))?;
    run_adb(&["install", "-r", path])
}

pub fn uninstall_package(package: &str) -> Result<String, String> {
    wait_for_boot(Duration::from_secs(60))?;
    run_adb(&["uninstall", package])
}

pub fn list_third_party_packages() -> Result<Vec<InstalledApp>, String> {
    wait_for_boot(Duration::from_secs(60))?;
    let out = run_adb(&["shell", "pm", "list", "packages", "-3"])?;
    let mut apps = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if let Some(pkg) = line.strip_prefix("package:") {
            apps.push(InstalledApp {
                package_name: pkg.trim().to_string(),
            });
        }
    }
    apps.sort_by(|a, b| a.package_name.cmp(&b.package_name));
    Ok(apps)
}

pub fn launch_package(package: &str) -> Result<String, String> {
    wait_for_boot(Duration::from_secs(60))?;
    run_adb(&[
        "shell",
        "monkey",
        "-p",
        package,
        "-c",
        "android.intent.category.LAUNCHER",
        "1",
    ])
}

fn disable_package(package: &str) {
    let _ = run_adb(&["shell", "pm", "disable-user", "--user", "0", package]);
}

fn shell_trim(args: &[&str]) -> String {
    run_adb(args)
        .unwrap_or_default()
        .trim()
        .trim_matches('\r')
        .to_string()
}

/// Türkiye / Türkçe: dil, bölge, saat dilimi, 24 saat, Wi‑Fi ülke kodu.
pub fn apply_turkey_locale() -> Result<(), String> {
    wait_for_boot(Duration::from_secs(60))?;
    let _ = run_adb(&["root"]);
    std::thread::sleep(Duration::from_millis(800));

    let prev = shell_trim(&["shell", "getprop", "persist.sys.locale"]);

    let _ = run_adb(&["shell", "setprop", "persist.sys.locale", "tr-TR"]);
    let _ = run_adb(&["shell", "setprop", "persist.sys.language", "tr"]);
    let _ = run_adb(&["shell", "setprop", "persist.sys.country", "TR"]);
    let _ = run_adb(&["shell", "setprop", "persist.sys.timezone", "Europe/Istanbul"]);
    let _ = run_adb(&["shell", "settings", "put", "system", "system_locales", "tr-TR"]);
    let _ = run_adb(&["shell", "settings", "put", "system", "time_12_24", "24"]);
    let _ = run_adb(&["shell", "settings", "put", "global", "auto_time_zone", "0"]);
    let _ = run_adb(&["shell", "settings", "put", "global", "auto_time", "1"]);
    let _ = run_adb(&["shell", "cmd", "alarm", "set-timezone", "Europe/Istanbul"]);
    let _ = run_adb(&["shell", "settings", "put", "global", "wifi_country_code", "tr"]);
    let _ = run_adb(&["shell", "cmd", "wifi", "force-country-code", "enabled", "TR"]);
    let _ = run_adb(&["shell", "setprop", "gsm.sim.operator.iso-country", "tr"]);
    let _ = run_adb(&["shell", "setprop", "gsm.operator.iso-country", "tr"]);
    let _ = run_adb(&["shell", "setprop", "gsm.sim.operator.numeric", "28601"]);
    let _ = run_adb(&["shell", "setprop", "gsm.operator.numeric", "28601"]);
    let _ = run_adb(&[
        "shell",
        "ime",
        "enable",
        "com.google.android.inputmethod.latin/com.android.inputmethod.latin.LatinIME",
    ]);
    let _ = run_adb(&[
        "shell",
        "ime",
        "set",
        "com.google.android.inputmethod.latin/com.android.inputmethod.latin.LatinIME",
    ]);

    // Dil yeni değiştiyse sistem UI için zygote yenile
    if prev != "tr-TR" {
        let _ = run_adb(&["shell", "stop"]);
        std::thread::sleep(Duration::from_secs(2));
        let _ = run_adb(&["shell", "start"]);
        wait_for_boot(Duration::from_secs(90))?;
    }

    Ok(())
}

pub fn apply_fast_profile() -> Result<(), String> {
    wait_for_boot(Duration::from_secs(60))?;
    let _ = apply_turkey_locale();

    let _ = run_adb(&["shell", "settings", "put", "system", "accelerometer_rotation", "1"]);
    let _ = run_adb(&["shell", "settings", "put", "system", "user_rotation", "0"]);
    let _ = run_adb(&["shell", "wm", "size", "reset"]);
    let _ = run_adb(&["shell", "wm", "density", "reset"]);
    let _ = run_adb(&["shell", "settings", "put", "secure", "navigation_mode", "0"]);
    let _ = run_adb(&[
        "shell",
        "cmd",
        "overlay",
        "enable",
        "com.android.internal.systemui.navbar.threebutton",
    ]);

    // Animasyonları kapat
    let _ = run_adb(&["shell", "settings", "put", "global", "window_animation_scale", "0"]);
    let _ = run_adb(&["shell", "settings", "put", "global", "transition_animation_scale", "0"]);
    let _ = run_adb(&["shell", "settings", "put", "global", "animator_duration_scale", "0"]);
    let _ = run_adb(&["shell", "settings", "put", "global", "stay_on_while_plugged_in", "3"]);
    let _ = run_adb(&["shell", "svc", "power", "stayon", "true"]);
    let _ = run_adb(&["shell", "settings", "put", "system", "screen_off_timeout", "2147483647"]);

    // Medya sesi açık
    let _ = run_adb(&["shell", "settings", "put", "system", "volume_music_speaker", "15"]);

    // Arka plan Google uygulamalarını durdur (RAM)
    for pkg in [
        "com.google.android.apps.photos",
        "com.google.android.gm",
        "com.google.android.youtube",
        "com.google.android.googlequicksearchbox",
        "com.google.android.apps.maps",
        "com.google.android.apps.docs",
        "com.google.android.calendar",
        "com.google.android.contacts",
        "com.google.android.deskclock",
        "com.google.android.videos",
        "com.google.android.music",
        "com.android.vending",
    ] {
        disable_package(pkg);
    }

    Ok(())
}

/// Eski ad; hız profiline yönlendirir.
pub fn apply_tablet_profile() -> Result<(), String> {
    apply_fast_profile()
}

pub fn is_online() -> bool {
    devices().map(|d| !d.is_empty()).unwrap_or(false)
}

pub fn emu_kill() -> Result<(), String> {
    let adb = paths::platform_tools_adb();
    if !adb.exists() {
        return Ok(());
    }
    let _ = Command::new(adb).args(["emu", "kill"]).output();
    Ok(())
}
