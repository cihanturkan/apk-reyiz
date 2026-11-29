use std::fs;
use std::path::PathBuf;

pub const AVD_NAME: &str = "apk_reyiz_phone";
pub const SNAPSHOT_NAME: &str = "default_boot";
pub const SYSTEM_IMAGE: &str = "system-images;android-34;google_apis;x86_64";
pub const DEVICE_ID: &str = "medium_tablet";

pub fn data_root() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".apk-reyiz")
}

pub fn ensure_dirs() -> std::io::Result<PathBuf> {
    let root = data_root();
    fs::create_dir_all(root.join("sdk"))?;
    fs::create_dir_all(root.join("avd"))?;
    fs::create_dir_all(root.join("jdk"))?;
    fs::create_dir_all(root.join("downloads"))?;
    fs::create_dir_all(root.join("logs"))?;
    Ok(root)
}

pub fn sdk_root() -> PathBuf {
    data_root().join("sdk")
}

pub fn avd_home() -> PathBuf {
    data_root().join("avd")
}

pub fn jdk_root() -> PathBuf {
    data_root().join("jdk")
}

pub fn config_path() -> PathBuf {
    data_root().join("config.json")
}

pub fn cmdline_tools_bin() -> PathBuf {
    sdk_root().join("cmdline-tools").join("latest").join("bin")
}

pub fn sdkmanager_path() -> PathBuf {
    cmdline_tools_bin().join("sdkmanager")
}

pub fn avdmanager_path() -> PathBuf {
    cmdline_tools_bin().join("avdmanager")
}

pub fn platform_tools_adb() -> PathBuf {
    sdk_root().join("platform-tools").join("adb")
}

pub fn emulator_bin() -> PathBuf {
    sdk_root().join("emulator").join("emulator")
}

pub fn java_home() -> Option<PathBuf> {
    let root = jdk_root();
    if !root.exists() {
        return None;
    }
    // Temurin extracts as jdk-17.x.x+x
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.join("bin").join("java").exists() {
                return Some(path);
            }
        }
    }
    None
}
