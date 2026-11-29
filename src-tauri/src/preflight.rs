use serde::Serialize;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::paths;

/// İlk açılış / dağıtım için host sağlık kontrolü.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightReport {
    pub ok: bool,
    pub can_setup: bool,
    pub can_run_emulator: bool,
    pub free_disk_gb: f64,
    pub disk_ok: bool,
    pub kvm_device: bool,
    pub kvm_writable: bool,
    pub kvm_ok: bool,
    pub cpu_cores: u32,
    pub mem_total_gb: f64,
    pub mem_ok: bool,
    pub wmctrl: bool,
    pub python_gtk: bool,
    pub side_panel_ok: bool,
    pub display: bool,
    pub warnings: Vec<String>,
    pub blockers: Vec<String>,
}

pub fn check() -> PreflightReport {
    let _ = paths::ensure_dirs();
    let free_disk_gb = free_gb(paths::data_root().as_path()).unwrap_or(0.0);
    // İlk kurulum ~10 GB; sonrasında 2 GB boş kalsın
    let disk_ok = free_disk_gb >= 10.0
        || (paths::emulator_bin().exists() && free_disk_gb >= 2.0);

    let kvm_device = Path::new("/dev/kvm").exists();
    let kvm_writable = kvm_device
        && fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/kvm")
            .is_ok();
    let kvm_ok = kvm_writable;

    let cpu_cores = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1);
    let mem_total_gb = mem_total_gb().unwrap_or(0.0);
    let mem_ok = mem_total_gb >= 7.0;

    let wmctrl = which("wmctrl");
    let python_gtk = python_has_gtk();
    let side_panel_ok = wmctrl && python_gtk;
    let display = std::env::var_os("DISPLAY").is_some()
        || std::env::var_os("WAYLAND_DISPLAY").is_some();

    let mut warnings = Vec::new();
    let mut blockers = Vec::new();

    if !display {
        blockers.push("Görüntü sunucusu yok (DISPLAY/WAYLAND). Masaüstü oturumundan açın.".into());
    }
    if !disk_ok {
        blockers.push(format!(
            "Disk alanı yetersiz (~{free_disk_gb:.1} GB boş). İlk kurulum için en az 10 GB gerekir."
        ));
    }
    if !kvm_device {
        blockers.push(
            "KVM yok (/dev/kvm). BIOS'ta sanallaştırmayı açın; emülatör pratikte kullanılamaz."
                .into(),
        );
    } else if !kvm_writable {
        blockers.push(
            "KVM var ama yazılamıyor. Kullanıcıyı `kvm` grubuna ekleyip oturumu yenileyin: sudo usermod -aG kvm $USER"
                .into(),
        );
    }
    if !mem_ok {
        warnings.push(format!(
            "RAM düşük (~{mem_total_gb:.1} GB). 8 GB üzeri önerilir; video uygulamaları takılabilir."
        ));
    }
    if cpu_cores < 4 {
        warnings.push(format!(
            "CPU çekirdeği az ({cpu_cores}). Emülatör yavaş olabilir."
        ));
    }
    if !wmctrl {
        warnings.push(
            "wmctrl yok — tam ekran/pencere şeridi sınırlı. Kurun: sudo apt install wmctrl".into(),
        );
    }
    if !python_gtk {
        warnings.push(
            "Python GTK yok — yan araç şeridi açılamayabilir. Kurun: sudo apt install python3-gi gir1.2-gtk-3.0"
                .into(),
        );
    }

    let can_setup = blockers.is_empty() || (display && disk_ok);
    let can_run_emulator = kvm_ok && display && disk_ok;
    let ok = blockers.is_empty() && warnings.is_empty();

    PreflightReport {
        ok,
        can_setup,
        can_run_emulator,
        free_disk_gb,
        disk_ok,
        kvm_device,
        kvm_writable,
        kvm_ok,
        cpu_cores,
        mem_total_gb,
        mem_ok,
        wmctrl,
        python_gtk,
        side_panel_ok,
        display,
        warnings,
        blockers,
    }
}

fn which(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn python_has_gtk() -> bool {
    Command::new("python3")
        .args([
            "-c",
            "import gi; gi.require_version('Gtk','3.0'); from gi.repository import Gtk",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn free_gb(path: &Path) -> Option<f64> {
    let output = Command::new("df")
        .args(["-B1", "--output=avail", path.to_str()?])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let avail: u64 = text
        .lines()
        .nth(1)?
        .trim()
        .parse()
        .ok()?;
    Some(avail as f64 / (1024.0 * 1024.0 * 1024.0))
}

fn mem_total_gb() -> Option<f64> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            let kb: f64 = rest.replace("kB", "").trim().parse().ok()?;
            return Some(kb / (1024.0 * 1024.0));
        }
    }
    None
}
