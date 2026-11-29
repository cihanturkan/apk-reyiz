use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter};

use crate::config::AppConfig;
use crate::download::{self, download_file, extract_tar_gz, extract_zip};
use crate::paths::{self, SYSTEM_IMAGE};

const CMDTOOLS_URL: &str =
    "https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip";
const JDK_URL: &str =
    "https://api.adoptium.net/v3/binary/latest/17/ga/linux/x64/jdk/hotspot/normal/eclipse?project=jdk";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupProgress {
    pub stage: String,
    pub message: String,
    pub downloaded: Option<u64>,
    pub total: Option<u64>,
    pub percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SdkStatus {
    pub data_root: String,
    pub jdk_ready: bool,
    pub cmdline_tools_ready: bool,
    pub platform_tools_ready: bool,
    pub emulator_ready: bool,
    pub system_image_ready: bool,
    pub avd_ready: bool,
    pub setup_complete: bool,
    pub java_home: Option<String>,
    pub kvm_available: bool,
}

fn emit_progress(app: &AppHandle, stage: &str, message: &str, downloaded: Option<u64>, total: Option<u64>) {
    let percent = match (downloaded, total) {
        (Some(d), Some(t)) if t > 0 => Some(((d as f64 / t as f64) * 100.0).min(100.0) as u8),
        _ => None,
    };
    let _ = app.emit(
        "setup-progress",
        SetupProgress {
            stage: stage.to_string(),
            message: message.to_string(),
            downloaded,
            total,
            percent,
        },
    );
}

fn run_checked(mut cmd: Command, label: &str) -> Result<String, String> {
    let output = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("{label} çalıştırılamadı: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(format!(
            "{label} başarısız ({}):\n{stdout}\n{stderr}",
            output.status
        ));
    }
    Ok(if stdout.is_empty() { stderr } else { stdout })
}

fn with_java_env(cmd: &mut Command) {
    if let Some(java_home) = paths::java_home() {
        cmd.env("JAVA_HOME", &java_home);
        let path = std::env::var("PATH").unwrap_or_default();
        cmd.env(
            "PATH",
            format!("{}:{path}", java_home.join("bin").display()),
        );
    }
    cmd.env("ANDROID_HOME", paths::sdk_root());
    cmd.env("ANDROID_SDK_ROOT", paths::sdk_root());
    cmd.env("ANDROID_AVD_HOME", paths::avd_home());
}

pub fn get_status() -> SdkStatus {
    let _ = paths::ensure_dirs();
    let config = AppConfig::load();
    let jdk = paths::java_home();
    SdkStatus {
        data_root: paths::data_root().display().to_string(),
        jdk_ready: jdk.as_ref().map(|p| p.join("bin").join("java").exists()).unwrap_or(false),
        cmdline_tools_ready: paths::sdkmanager_path().exists(),
        platform_tools_ready: paths::platform_tools_adb().exists(),
        emulator_ready: paths::emulator_bin().exists(),
        system_image_ready: system_image_installed(),
        avd_ready: avd_exists(&config.avd_name),
        setup_complete: config.setup_complete
            && paths::sdkmanager_path().exists()
            && paths::platform_tools_adb().exists()
            && paths::emulator_bin().exists()
            && system_image_installed()
            && avd_exists(&config.avd_name),
        java_home: jdk.map(|p| p.display().to_string()),
        kvm_available: PathBuf::from("/dev/kvm").exists(),
    }
}

fn system_image_installed() -> bool {
    paths::sdk_root()
        .join("system-images")
        .join("android-34")
        .join("google_apis")
        .join("x86_64")
        .exists()
}

fn avd_exists(name: &str) -> bool {
    paths::avd_home().join(format!("{name}.ini")).exists()
        || paths::avd_home().join(format!("{name}.avd")).exists()
}

pub fn ensure_ready(app: &AppHandle) -> Result<SdkStatus, String> {
    paths::ensure_dirs().map_err(|e| e.to_string())?;
    let mut config = AppConfig::load();

    ensure_jdk(app)?;
    ensure_cmdline_tools(app)?;
    accept_licenses(app)?;
    install_sdk_packages(app)?;
    ensure_avd(app, &config.avd_name)?;

    config.setup_complete = true;
    config.licenses_accepted = true;
    config.save()?;

    emit_progress(app, "done", "Kurulum tamamlandı", None, None);
    Ok(get_status())
}

fn ensure_jdk(app: &AppHandle) -> Result<(), String> {
    if paths::java_home().is_some() {
        emit_progress(app, "jdk", "JDK hazır", None, None);
        return Ok(());
    }

    emit_progress(app, "jdk", "JDK indiriliyor…", Some(0), None);
    let archive = paths::data_root().join("downloads").join("jdk17.tar.gz");
    download_file(JDK_URL, &archive, &|downloaded, total| {
        emit_progress(
            app,
            "jdk",
            "JDK indiriliyor…",
            Some(downloaded),
            total,
        );
    })?;

    emit_progress(app, "jdk", "JDK çıkarılıyor…", None, None);
    let jdk_root = paths::jdk_root();
    // Clear incomplete extracts
    if jdk_root.exists() {
        for entry in fs::read_dir(&jdk_root).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.is_dir() {
                let _ = fs::remove_dir_all(&path);
            }
        }
    }
    extract_tar_gz(&archive, &jdk_root)?;

    if paths::java_home().is_none() {
        return Err("JDK çıkarıldı ama java bulunamadı".into());
    }
    emit_progress(app, "jdk", "JDK kuruldu", None, None);
    Ok(())
}

fn ensure_cmdline_tools(app: &AppHandle) -> Result<(), String> {
    if paths::sdkmanager_path().exists() {
        emit_progress(app, "cmdline", "cmdline-tools hazır", None, None);
        return Ok(());
    }

    emit_progress(app, "cmdline", "cmdline-tools indiriliyor…", Some(0), None);
    let archive = paths::data_root()
        .join("downloads")
        .join("cmdline-tools.zip");
    download_file(CMDTOOLS_URL, &archive, &|downloaded, total| {
        emit_progress(
            app,
            "cmdline",
            "cmdline-tools indiriliyor…",
            Some(downloaded),
            total,
        );
    })?;

    emit_progress(app, "cmdline", "cmdline-tools çıkarılıyor…", None, None);
    let extract_tmp = paths::data_root().join("downloads").join("cmdline-extract");
    if extract_tmp.exists() {
        fs::remove_dir_all(&extract_tmp).map_err(|e| e.to_string())?;
    }
    extract_zip(&archive, &extract_tmp)?;

    // Zip contains "cmdline-tools/" — move to sdk/cmdline-tools/latest
    let source = download::find_extracted_dir(&extract_tmp, "bin/sdkmanager")
        .or_else(|| download::find_extracted_dir(&extract_tmp.join("cmdline-tools"), "bin/sdkmanager"))
        .ok_or_else(|| "cmdline-tools içinde sdkmanager bulunamadı".to_string())?;

    let dest = paths::sdk_root().join("cmdline-tools").join("latest");
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::rename(&source, &dest).map_err(|e| e.to_string())?;

    // Make scripts executable
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in ["sdkmanager", "avdmanager"] {
            let bin = dest.join("bin").join(name);
            if bin.exists() {
                let mut perms = fs::metadata(&bin).map_err(|e| e.to_string())?.permissions();
                perms.set_mode(0o755);
                fs::set_permissions(&bin, perms).map_err(|e| e.to_string())?;
            }
        }
    }

    emit_progress(app, "cmdline", "cmdline-tools kuruldu", None, None);
    Ok(())
}

fn accept_licenses(app: &AppHandle) -> Result<(), String> {
    emit_progress(app, "licenses", "SDK lisansları kabul ediliyor…", None, None);
    let mut cmd = Command::new("bash");
    cmd.arg("-lc").arg(format!(
        "yes | '{}' --sdk_root='{}' --licenses",
        paths::sdkmanager_path().display(),
        paths::sdk_root().display()
    ));
    with_java_env(&mut cmd);
    // Licenses may return non-zero on some versions even after accept; tolerate output.
    let _ = cmd.output();
    Ok(())
}

fn install_sdk_packages(app: &AppHandle) -> Result<(), String> {
    let packages = [
        "platform-tools",
        "emulator",
        "platforms;android-34",
        SYSTEM_IMAGE,
    ];

    for pkg in packages {
        if pkg == "platform-tools" && paths::platform_tools_adb().exists() {
            continue;
        }
        if pkg == "emulator" && paths::emulator_bin().exists() {
            continue;
        }
        if pkg == SYSTEM_IMAGE && system_image_installed() {
            continue;
        }
        if pkg.starts_with("platforms;")
            && paths::sdk_root()
                .join("platforms")
                .join("android-34")
                .exists()
        {
            continue;
        }

        emit_progress(
            app,
            "packages",
            &format!("SDK paketi kuruluyor: {pkg}"),
            None,
            None,
        );

        let mut cmd = Command::new(paths::sdkmanager_path());
        cmd.arg(format!("--sdk_root={}", paths::sdk_root().display()));
        cmd.arg(pkg);
        with_java_env(&mut cmd);
        // sdkmanager may prompt; feed yes
        cmd.stdin(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("sdkmanager başlatılamadı: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = writeln!(stdin, "y");
        }
        let output = child
            .wait_with_output()
            .map_err(|e| format!("sdkmanager beklenirken hata: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(format!(
                "sdkmanager '{pkg}' başarısız:\n{stdout}\n{stderr}"
            ));
        }
    }

    emit_progress(app, "packages", "SDK paketleri hazır", None, None);
    Ok(())
}

pub fn ensure_avd(app: &AppHandle, name: &str) -> Result<(), String> {
    if avd_exists(name) {
        emit_progress(app, "avd", "AVD hazır", None, None);
        return Ok(());
    }

    emit_progress(app, "avd", &format!("AVD oluşturuluyor: {name}"), None, None);

    let mut cmd = Command::new("bash");
    cmd.arg("-lc").arg(format!(
        "echo no | '{}' create avd -n '{}' -k '{}' -d '{}' --force",
        paths::avdmanager_path().display(),
        name,
        SYSTEM_IMAGE,
        paths::DEVICE_ID
    ));
    with_java_env(&mut cmd);
    run_checked(cmd, "avdmanager")?;

    // Tune config for quick boot / performance
    let avd_dir = paths::avd_home().join(format!("{name}.avd"));
    let config_ini = avd_dir.join("config.ini");
    if config_ini.exists() {
        let mut contents = fs::read_to_string(&config_ini).map_err(|e| e.to_string())?;
        for (key, value) in [
            ("hw.keyboard", "yes"),
            ("hw.cpu.ncore", "2"),
            ("hw.ramSize", "1536"),
            ("vm.heapSize", "256M"),
            ("disk.dataPartition.size", "8G"),
            ("hw.gpu.enabled", "yes"),
            ("hw.gpu.mode", "host"),
            ("hw.initialOrientation", "landscape"),
            ("hw.lcd.width", "960"),
            ("hw.lcd.height", "540"),
            ("hw.lcd.density", "160"),
            ("hw.lcd.vsync", "30"),
            ("showDeviceFrame", "no"),
            ("hw.audioInput", "no"),
            ("hw.camera.back", "none"),
            ("hw.camera.front", "none"),
            ("hw.gps", "no"),
            ("fastboot.chosenSnapshotFile", paths::SNAPSHOT_NAME),
            ("fastboot.forceChosenSnapshotBoot", "yes"),
            ("fastboot.forceColdBoot", "no"),
        ] {
            upsert_ini_value(&mut contents, key, value);
        }
        fs::write(&config_ini, contents).map_err(|e| e.to_string())?;
    }

    emit_progress(app, "avd", "AVD oluşturuldu", None, None);
    Ok(())
}

fn upsert_ini_value(contents: &mut String, key: &str, value: &str) {
    let prefix = format!("{key}=");
    let mut replaced = false;
    let updated = contents
        .lines()
        .map(|line| {
            if line.starts_with(&prefix) {
                replaced = true;
                format!("{key}={value}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    *contents = updated;
    if !replaced {
        if !contents.ends_with('\n') {
            contents.push('\n');
        }
        contents.push_str(&format!("{key}={value}\n"));
    } else if !contents.ends_with('\n') {
        contents.push('\n');
    }
}
