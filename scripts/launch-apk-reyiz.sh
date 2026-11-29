#!/usr/bin/env bash
# APK Reyiz — tek tık: kontrol paneli (varsa) veya emülatör + yan şerit
set -euo pipefail

export ANDROID_HOME="${HOME}/.apk-reyiz/sdk"
export ANDROID_SDK_ROOT="${ANDROID_HOME}"
export ANDROID_AVD_HOME="${HOME}/.apk-reyiz/avd"
export PATH="${ANDROID_HOME}/emulator:${ANDROID_HOME}/platform-tools:${PATH}"
export QEMU_AUDIO_DRV=pa
export SDL_AUDIODRIVER=pulse
export PULSE_SERVER="${PULSE_SERVER:-unix:${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/pulse/native}"
export PULSE_LATENCY_MSEC=200
export QEMU_AUDIO_TIMER_PERIOD=20
export QEMU_PA_SAMPLES=4096
export ANDROID_EMU_VK_DISABLE=1

AVD_NAME="apk_reyiz_phone"
EMU="${ANDROID_HOME}/emulator/emulator"
ADB="${ANDROID_HOME}/platform-tools/adb"
LOG="${HOME}/.apk-reyiz/logs/launcher.log"
PANEL="${HOME}/.apk-reyiz/window-sidepanel.py"
BIN_PATH_FILE="${HOME}/.apk-reyiz/app-binary.path"

mkdir -p "${HOME}/.apk-reyiz/logs"

notify() {
  if command -v notify-send >/dev/null 2>&1; then
    notify-send -a "APK Reyiz" "$1" "${2:-}" || true
  fi
}

# Tercih: kayıtlı Tauri / release ikilisi
if [[ -f "${BIN_PATH_FILE}" ]]; then
  APP_BIN="$(tr -d '\r\n' < "${BIN_PATH_FILE}")"
  if [[ -x "${APP_BIN}" ]]; then
    exec "${APP_BIN}"
  fi
fi

# Yaygın konumlar
for cand in \
  "${HOME}/.local/bin/apk-reyiz" \
  "${HOME}/.apk-reyiz/apk-reyiz"
do
  if [[ -x "${cand}" ]]; then
    exec "${cand}"
  fi
done

start_panel() {
  if pgrep -f "python3.*window-sidepanel.py" >/dev/null 2>&1; then
    return 0
  fi
  if [[ -f "${PANEL}" ]]; then
    nohup python3 "${PANEL}" >/dev/null 2>&1 &
  fi
}

tune_guest() {
  "${ADB}" root >/dev/null 2>&1 || true
  sleep 0.4
  local prev
  prev="$("${ADB}" shell getprop persist.sys.locale 2>/dev/null | tr -d '\r' || true)"
  "${ADB}" shell setprop persist.sys.locale tr-TR >/dev/null 2>&1 || true
  "${ADB}" shell setprop persist.sys.language tr >/dev/null 2>&1 || true
  "${ADB}" shell setprop persist.sys.country TR >/dev/null 2>&1 || true
  "${ADB}" shell setprop persist.sys.timezone Europe/Istanbul >/dev/null 2>&1 || true
  "${ADB}" shell settings put system system_locales tr-TR >/dev/null 2>&1 || true
  "${ADB}" shell settings put system time_12_24 24 >/dev/null 2>&1 || true
  "${ADB}" shell settings put global auto_time_zone 0 >/dev/null 2>&1 || true
  "${ADB}" shell cmd alarm set-timezone Europe/Istanbul >/dev/null 2>&1 || true
  "${ADB}" shell cmd wifi force-country-code enabled TR >/dev/null 2>&1 || true
  if [[ "${prev}" != "tr-TR" ]]; then
    "${ADB}" shell stop >/dev/null 2>&1 || true
    sleep 2
    "${ADB}" shell start >/dev/null 2>&1 || true
    for _ in $(seq 1 45); do
      [[ "$("${ADB}" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == "1" ]] && break
      sleep 2
    done
  fi
  "${ADB}" shell settings put system accelerometer_rotation 1 >/dev/null 2>&1 || true
  "${ADB}" shell settings put system user_rotation 0 >/dev/null 2>&1 || true
  "${ADB}" shell wm size reset >/dev/null 2>&1 || true
  "${ADB}" shell wm density reset >/dev/null 2>&1 || true
  "${ADB}" shell settings put secure navigation_mode 0 >/dev/null 2>&1 || true
  "${ADB}" shell cmd overlay enable com.android.internal.systemui.navbar.threebutton >/dev/null 2>&1 || true
  "${ADB}" shell settings put global window_animation_scale 0 >/dev/null 2>&1 || true
  "${ADB}" shell settings put global transition_animation_scale 0 >/dev/null 2>&1 || true
  "${ADB}" shell settings put global animator_duration_scale 0 >/dev/null 2>&1 || true
  "${ADB}" shell settings put global stay_on_while_plugged_in 3 >/dev/null 2>&1 || true
  "${ADB}" shell settings put system screen_off_timeout 2147483647 >/dev/null 2>&1 || true
  "${ADB}" shell settings put system volume_music_speaker 15 >/dev/null 2>&1 || true
}

if [[ ! -x "${EMU}" ]]; then
  notify "APK Reyiz" "Kurulum tamamlanmamış. Önce APK Reyiz uygulamasını açıp kurulumu bitirin."
  exit 1
fi

if [[ ! -e /dev/kvm ]]; then
  notify "APK Reyiz" "KVM yok — emülatör çok yavaş veya açılmaz."
fi

start_panel

if "${ADB}" devices 2>/dev/null | awk 'NR>1 && $2=="device"{found=1} END{exit !found}'; then
  notify "APK Reyiz" "Emülatör zaten çalışıyor."
  exit 0
fi

notify "APK Reyiz" "Emülatör başlatılıyor…"
nohup "${EMU}" \
  -avd "${AVD_NAME}" \
  -netdelay none \
  -netspeed full \
  -gpu host \
  -accel on \
  -memory 1536 \
  -cores 2 \
  -no-boot-anim \
  -no-metrics \
  -audio pa \
  -feature -Vulkan,-Wifi,-Camera \
  >"${LOG}" 2>&1 &

(
  for _ in $(seq 1 90); do
    boot="$("${ADB}" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)"
    if [[ "${boot}" == "1" ]]; then
      tune_guest
      start_panel
      if [[ ! -d "${ANDROID_AVD_HOME}/${AVD_NAME}.avd/snapshots/default_boot" ]]; then
        "${ADB}" emu avd snapshot save default_boot >/dev/null 2>&1 || true
      fi
      notify "APK Reyiz" "Hazır."
      exit 0
    fi
    sleep 2
  done
  notify "APK Reyiz" "Açılış zaman aşımı."
) &

exit 0
