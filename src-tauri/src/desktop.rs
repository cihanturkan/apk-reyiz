use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::emulator;
use crate::paths;

const LAUNCHER_SH: &str = include_str!("../../scripts/launch-apk-reyiz.sh");

pub fn install_desktop_entry(exec_path: Option<String>) -> Result<String, String> {
    let home = dirs::home_dir().ok_or_else(|| "Ev dizini bulunamadı".to_string())?;
    let apps_dir = home.join(".local").join("share").join("applications");
    fs::create_dir_all(&apps_dir).map_err(|e| e.to_string())?;
    let _ = paths::ensure_dirs();

    let exec = resolve_exec(exec_path)?;
    // Sonraki launcher çağrıları için binary yolunu sakla
    let _ = fs::write(paths::data_root().join("app-binary.path"), &exec);

    install_runtime_helpers()?;
    let _ = install_icon();

    let icon = paths::data_root().join("icon.png");
    let icon_str = if icon.exists() {
        icon.display().to_string()
    } else {
        "application-x-executable".into()
    };

    let content = format!(
        "[Desktop Entry]\n\
         Version=1.0\n\
         Type=Application\n\
         Name=APK Reyiz\n\
         Comment=Android emülatör kontrol paneli\n\
         Exec=\"{exec}\"\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Utility;Emulator;\n\
         StartupWMClass=APK Reyiz\n\
         StartupNotify=true\n",
        exec = exec,
        icon = icon_str
    );

    let desktop_path = apps_dir.join("apk-reyiz.desktop");
    write_executable(&desktop_path, &content)?;

    let mut links = vec![desktop_path.display().to_string()];
    for dir_name in ["Desktop", "Masaüstü"] {
        let dir = home.join(dir_name);
        if dir.is_dir() {
            let link = dir.join("APK Reyiz.desktop");
            write_executable(&link, &content)?;
            let _ = Command::new("gio")
                .args(["set", &link.display().to_string(), "metadata::trusted", "true"])
                .output();
            links.push(link.display().to_string());
        }
    }

    let _ = Command::new("update-desktop-database")
        .arg(&apps_dir)
        .output();

    Ok(links.join("\n"))
}

pub fn install_runtime_helpers() -> Result<(), String> {
    let _ = paths::ensure_dirs();
    let launcher = paths::data_root().join("launch-apk-reyiz.sh");
    write_executable(&launcher, LAUNCHER_SH)?;
    emulator::install_side_panel_script();
    Ok(())
}

fn install_icon() -> Result<(), String> {
    let dest = paths::data_root().join("icon.png");
    if dest.exists() {
        return Ok(());
    }
    // Release / dev: ikon exe yanında veya kaynak ağacında olabilir
    let candidates = [
        PathBuf::from("icons/128x128.png"),
        PathBuf::from("src-tauri/icons/128x128.png"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in ["icon.png", "128x128.png"] {
                let p = dir.join(name);
                if p.exists() {
                    fs::copy(&p, &dest).map_err(|e| e.to_string())?;
                    return Ok(());
                }
            }
        }
    }
    for c in candidates {
        if c.exists() {
            fs::copy(&c, &dest).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Ok(())
}

fn write_executable(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, content).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(path).map_err(|e| e.to_string())?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn resolve_exec(explicit: Option<String>) -> Result<String, String> {
    if let Some(path) = explicit {
        if PathBuf::from(&path).exists() {
            return Ok(path);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let s = exe.display().to_string();
        // cargo/tauri dev proxy değilse kullan
        if !s.contains("target/debug/apk-reyiz") || exe.exists() {
            return Ok(s);
        }
    }
    Err("Çalıştırılabilir dosya yolu bulunamadı".into())
}
