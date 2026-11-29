import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import "./App.css";

type EmulatorPhase =
  | "needsSetup"
  | "stopped"
  | "starting"
  | "booting"
  | "ready"
  | "stopping"
  | "error";

type SdkStatus = {
  dataRoot: string;
  jdkReady: boolean;
  cmdlineToolsReady: boolean;
  platformToolsReady: boolean;
  emulatorReady: boolean;
  systemImageReady: boolean;
  avdReady: boolean;
  setupComplete: boolean;
  javaHome?: string | null;
  kvmAvailable: boolean;
};

type EmulatorStatus = {
  phase: EmulatorPhase;
  message: string;
  avdName: string;
  pid?: number | null;
  hasSnapshot: boolean;
};

type SetupProgress = {
  stage: string;
  message: string;
  downloaded?: number | null;
  total?: number | null;
  percent?: number | null;
};

type InstalledApp = { packageName: string };

type AppConfig = {
  avdName: string;
  snapshotName: string;
  setupComplete: boolean;
  autoStartEmulator: boolean;
  licensesAccepted: boolean;
};

type PreflightReport = {
  ok: boolean;
  canSetup: boolean;
  canRunEmulator: boolean;
  freeDiskGb: number;
  diskOk: boolean;
  kvmOk: boolean;
  cpuCores: number;
  memTotalGb: number;
  memOk: boolean;
  sidePanelOk: boolean;
  warnings: string[];
  blockers: string[];
};

const PHASE_LABEL: Record<EmulatorPhase, string> = {
  needsSetup: "Kurulum gerekli",
  stopped: "Kapalı",
  starting: "Başlatılıyor",
  booting: "Açılıyor",
  ready: "Hazır",
  stopping: "Kapanıyor",
  error: "Hata",
};

function formatBytes(n?: number | null) {
  if (!n && n !== 0) return "";
  const units = ["B", "KB", "MB", "GB"];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export default function App() {
  const [sdk, setSdk] = useState<SdkStatus | null>(null);
  const [emu, setEmu] = useState<EmulatorStatus | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [progress, setProgress] = useState<SetupProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const [preflight, setPreflight] = useState<PreflightReport | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast(null), 3500);
  }, []);

  const refresh = useCallback(async () => {
    const [sdkStatus, emuStatus, cfg, health] = await Promise.all([
      invoke<SdkStatus>("get_sdk_status"),
      invoke<EmulatorStatus>("get_emulator_status"),
      invoke<AppConfig>("get_config"),
      invoke<PreflightReport>("get_preflight"),
    ]);
    setSdk(sdkStatus);
    setEmu(emuStatus);
    setConfig(cfg);
    setPreflight(health);
    if (emuStatus.phase === "ready") {
      try {
        const list = await invoke<InstalledApp[]>("list_packages");
        setApps(list);
      } catch {
        /* cihaz henüz hazır olmayabilir */
      }
    }
  }, []);

  useEffect(() => {
    refresh().catch((e) => setError(String(e)));

    const unsubs: Array<() => void> = [];
    const isTauriRuntime = "__TAURI_INTERNALS__" in window;

    if (isTauriRuntime) {
      listen<SetupProgress>("setup-progress", (ev) => setProgress(ev.payload))
        .then((u) => unsubs.push(u))
        .catch(() => undefined);
      listen<SdkStatus>("setup-finished", (ev) => {
        setSdk(ev.payload);
        setBusy(false);
        setProgress({ stage: "done", message: "Kurulum tamamlandı", percent: 100 });
        showToast("Kurulum tamamlandı");
        void refresh();
      })
        .then((u) => unsubs.push(u))
        .catch(() => undefined);
      listen<string>("setup-error", (ev) => {
        setBusy(false);
        setError(ev.payload);
      })
        .then((u) => unsubs.push(u))
        .catch(() => undefined);
      listen<EmulatorStatus>("emulator-status", (ev) => {
        setEmu(ev.payload);
        if (ev.payload.phase === "ready") {
          invoke<InstalledApp[]>("list_packages")
            .then(setApps)
            .catch(() => undefined);
        }
      })
        .then((u) => unsubs.push(u))
        .catch(() => undefined);
    }

    const poll = window.setInterval(() => {
      invoke<EmulatorStatus>("get_emulator_status")
        .then(setEmu)
        .catch(() => undefined);
    }, 2500);

    if (isTauriRuntime) {
      try {
        getCurrentWebview()
          .onDragDropEvent((event) => {
            if (event.payload.type === "over" || event.payload.type === "enter") {
              setDragOver(true);
            } else if (event.payload.type === "leave") {
              setDragOver(false);
            } else if (event.payload.type === "drop") {
              setDragOver(false);
              const paths = event.payload.paths ?? [];
              const apk = paths.find((p) => p.toLowerCase().endsWith(".apk"));
              if (apk) {
                void doInstall(apk);
              } else {
                setError("Yalnızca .apk dosyalarını bırakın");
              }
            }
          })
          .then((unlisten) => unsubs.push(unlisten))
          .catch(() => undefined);
      } catch {
        /* Tauri webview henüz hazır değil */
      }
    }

    return () => {
      window.clearInterval(poll);
      unsubs.forEach((u) => u());
    };
  }, [refresh]);

  const phase = emu?.phase ?? "needsSetup";
  const canControl = Boolean(sdk?.setupComplete);
  const isRunning = phase === "ready" || phase === "booting" || phase === "starting";

  const checklist = useMemo(() => {
    if (!sdk) return [];
    return [
      { ok: sdk.jdkReady, label: "JDK 17" },
      { ok: sdk.cmdlineToolsReady, label: "cmdline-tools" },
      { ok: sdk.platformToolsReady, label: "platform-tools (adb)" },
      { ok: sdk.emulatorReady, label: "Android Emulator" },
      { ok: sdk.systemImageReady, label: "System image (API 34)" },
      { ok: sdk.avdReady, label: "AVD (apk_reyiz_phone)" },
      { ok: sdk.kvmAvailable, label: "KVM (/dev/kvm)" },
    ];
  }, [sdk]);

  async function doSetup() {
    if (preflight && preflight.blockers.length > 0) {
      setError(preflight.blockers.join("\n"));
      return;
    }
    setBusy(true);
    setError(null);
    setProgress({ stage: "start", message: "Kurulum başlıyor…" });
    try {
      await invoke("run_setup");
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  async function doStart() {
    if (preflight && !preflight.canRunEmulator) {
      setError(
        (preflight.blockers.length ? preflight.blockers : preflight.warnings).join("\n") ||
          "Sistem emülatör için hazır değil.",
      );
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const status = await invoke<EmulatorStatus>("start_emulator");
      setEmu(status);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function doStop() {
    setBusy(true);
    setError(null);
    try {
      const status = await invoke<EmulatorStatus>("stop_emulator");
      setEmu(status);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function doInstall(path: string) {
    if (phase !== "ready") {
      setError("APK kurmadan önce emülatörün tamamen hazır olmasını bekleyin.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const result = await invoke<string>("install_apk", { path });
      showToast(result || "APK kuruldu");
      const list = await invoke<InstalledApp[]>("list_packages");
      setApps(list);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function pickApk() {
    const selected = await open({
      multiple: false,
      filters: [{ name: "Android APK", extensions: ["apk"] }],
    });
    if (typeof selected === "string") {
      await doInstall(selected);
    }
  }

  async function launchApp(packageName: string) {
    try {
      await invoke("launch_package", { packageName });
      showToast(`${packageName} açıldı`);
    } catch (e) {
      setError(String(e));
    }
  }

  async function removeApp(packageName: string) {
    try {
      await invoke("uninstall_package", { packageName });
      setApps((prev) => prev.filter((a) => a.packageName !== packageName));
      showToast("Uygulama kaldırıldı");
    } catch (e) {
      setError(String(e));
    }
  }

  async function makeShortcut() {
    try {
      const path = await invoke<string>("install_desktop_shortcut");
      showToast(`Kısayol: ${path}`);
    } catch (e) {
      setError(String(e));
    }
  }

  async function applyTabletDisplay() {
    if (phase !== "ready") {
      setError("Önce emülatörün hazır olmasını bekleyin.");
      return;
    }
    try {
      await invoke("apply_tablet_display");
      showToast("Tablet / geniş ekran uygulandı");
    } catch (e) {
      setError(String(e));
    }
  }

  async function toggleAutoStart(enabled: boolean) {
    try {
      const cfg = await invoke<AppConfig>("set_auto_start", { enabled });
      setConfig(cfg);
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="app">
      <header className="top">
        <div>
          <p className="eyebrow">Masaüstü Android</p>
          <h1>APK Reyiz</h1>
        </div>
        <div className={`badge phase-${phase}`}>{PHASE_LABEL[phase]}</div>
      </header>

      <section className="status-row">
        <div className="status-card">
          <span className="label">AVD</span>
          <strong>{emu?.avdName ?? "—"}</strong>
        </div>
        <div className="status-card">
          <span className="label">Snapshot</span>
          <strong>{emu?.hasSnapshot ? "Hazır (hızlı açılış)" : "İlk boot sonrası oluşur"}</strong>
        </div>
        <div className="status-card">
          <span className="label">Veri</span>
          <strong className="mono">{sdk?.dataRoot ?? "~/.apk-reyiz"}</strong>
        </div>
      </section>

      {preflight && (preflight.blockers.length > 0 || preflight.warnings.length > 0) && (
        <section className={`panel health ${preflight.blockers.length ? "health-bad" : "health-warn"}`}>
          <h2>Sistem kontrolü</h2>
          <p className="hint">
            Disk {preflight.freeDiskGb.toFixed(1)} GB · RAM {preflight.memTotalGb.toFixed(1)} GB ·{" "}
            {preflight.cpuCores} çekirdek · KVM {preflight.kvmOk ? "tamam" : "yok"} · Yan şerit{" "}
            {preflight.sidePanelOk ? "tamam" : "eksik"}
          </p>
          {preflight.blockers.length > 0 && (
            <ul className="health-list blockers">
              {preflight.blockers.map((b) => (
                <li key={b}>{b}</li>
              ))}
            </ul>
          )}
          {preflight.warnings.length > 0 && (
            <ul className="health-list warnings">
              {preflight.warnings.map((w) => (
                <li key={w}>{w}</li>
              ))}
            </ul>
          )}
          <button disabled={busy} onClick={() => void refresh()}>
            Yeniden kontrol et
          </button>
        </section>
      )}

      {!sdk?.setupComplete && (
        <section className="panel setup">
          <h2>İlk kurulum</h2>
          <p>
            JDK, Android SDK, emülatör ve AVD <code>~/.apk-reyiz</code> altına kurulur. Bir kez
            indirilir; uygulamalar kalıcı kalır.
          </p>
          <ul className="checklist">
            {checklist.map((item) => (
              <li key={item.label} className={item.ok ? "ok" : ""}>
                <span>{item.ok ? "●" : "○"}</span> {item.label}
              </li>
            ))}
          </ul>
          {progress && (
            <div className="progress">
              <div className="progress-text">
                {progress.message}
                {progress.percent != null ? ` — %${progress.percent}` : ""}
                {progress.downloaded != null && (
                  <span>
                    {" "}
                    ({formatBytes(progress.downloaded)}
                    {progress.total ? ` / ${formatBytes(progress.total)}` : ""})
                  </span>
                )}
              </div>
              <div className="bar">
                <i style={{ width: `${progress.percent ?? (busy ? 15 : 0)}%` }} />
              </div>
            </div>
          )}
          <button
            className="primary"
            disabled={busy || Boolean(preflight?.blockers.length)}
            onClick={() => void doSetup()}
          >
            {busy ? "Kuruluyor…" : "Kurulumu başlat"}
          </button>
        </section>
      )}

      <section className="panel controls">
        <h2>Emülatör</h2>
        <p className="hint">
          {emu?.message || "Kontrol panelinden emülatörü yönetin."} Sağ şeritte tam ekran / çık
          (Esc) var.
        </p>
        <div className="actions">
          <button
            className="primary"
            disabled={busy || !canControl || isRunning || preflight?.canRunEmulator === false}
            onClick={() => void doStart()}
          >
            Başlat
          </button>
          <button
            disabled={busy || !canControl || phase === "stopped" || phase === "needsSetup"}
            onClick={() => void doStop()}
          >
            Durdur
          </button>
          <button disabled={busy} onClick={() => void makeShortcut()}>
            Masaüstü kısayolu
          </button>
          <button
            disabled={busy || phase !== "ready"}
            onClick={() => void applyTabletDisplay()}
          >
            Tablet / Geniş ekran
          </button>
          <label className="toggle">
            <input
              type="checkbox"
              checked={config?.autoStartEmulator ?? true}
              onChange={(e) => void toggleAutoStart(e.target.checked)}
            />
            Açılışta otomatik başlat
          </label>
        </div>
      </section>

      <section className={`panel drop ${dragOver ? "over" : ""}`}>
        <h2>APK kur</h2>
        <p>APK dosyasını buraya sürükleyip bırakın veya dosya seçin.</p>
        <div className="drop-zone">
          <p>Sürükle & bırak</p>
          <button disabled={busy || phase !== "ready"} onClick={() => void pickApk()}>
            APK seç
          </button>
        </div>
      </section>

      <section className="panel apps">
        <div className="apps-head">
          <h2>Kurulu uygulamalar</h2>
          <button
            disabled={busy || phase !== "ready"}
            onClick={() =>
              void invoke<InstalledApp[]>("list_packages")
                .then(setApps)
                .catch((e) => setError(String(e)))
            }
          >
            Yenile
          </button>
        </div>
        {phase !== "ready" && <p className="hint">Liste için emülatörün hazır olması gerekir.</p>}
        {phase === "ready" && apps.length === 0 && (
          <p className="hint">Henüz üçüncü taraf uygulama yok. Bir APK kurun.</p>
        )}
        <ul className="app-list">
          {apps.map((app) => (
            <li key={app.packageName}>
              <span className="pkg">{app.packageName}</span>
              <div className="row-actions">
                <button onClick={() => void launchApp(app.packageName)}>Aç</button>
                <button className="danger" onClick={() => void removeApp(app.packageName)}>
                  Kaldır
                </button>
              </div>
            </li>
          ))}
        </ul>
      </section>

      {error && (
        <div className="banner error" role="alert">
          {error}
          <button onClick={() => setError(null)}>Kapat</button>
        </div>
      )}
      {toast && <div className="banner toast">{toast}</div>}
    </div>
  );
}
