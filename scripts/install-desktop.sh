#!/usr/bin/env bash
set -euo pipefail

DATA_DIR="${HOME}/.apk-reyiz"
APP_DIR="${HOME}/.local/share/applications"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

mkdir -p "${DATA_DIR}/logs" "${APP_DIR}" "${HOME}/.local/bin"

# Release veya debug ikili
BIN=""
for cand in \
  "${ROOT}/src-tauri/target/release/apk-reyiz" \
  "${ROOT}/src-tauri/target/debug/apk-reyiz" \
  "${HOME}/.local/bin/apk-reyiz"
do
  if [[ -x "${cand}" ]]; then
    BIN="${cand}"
    break
  fi
done

if [[ -z "${BIN}" ]]; then
  echo "apk-reyiz ikilisi yok. Önce: npm run tauri build" >&2
  exit 1
fi

install -m 755 "${BIN}" "${HOME}/.local/bin/apk-reyiz"
echo "${HOME}/.local/bin/apk-reyiz" > "${DATA_DIR}/app-binary.path"

cp -f "${ROOT}/scripts/launch-apk-reyiz.sh" "${DATA_DIR}/launch-apk-reyiz.sh"
chmod +x "${DATA_DIR}/launch-apk-reyiz.sh"
cp -f "${ROOT}/scripts/window-sidepanel.py" "${DATA_DIR}/window-sidepanel.py"
chmod +x "${DATA_DIR}/window-sidepanel.py"

if [[ -f "${ROOT}/src-tauri/icons/128x128.png" ]]; then
  cp -f "${ROOT}/src-tauri/icons/128x128.png" "${DATA_DIR}/icon.png"
fi

EXEC="${HOME}/.local/bin/apk-reyiz"
ICON="${DATA_DIR}/icon.png"
[[ -f "${ICON}" ]] || ICON="application-x-executable"

CONTENT=$(cat <<EOF
[Desktop Entry]
Version=1.0
Type=Application
Name=APK Reyiz
Comment=Android emülatör kontrol paneli
Exec="${EXEC}"
Icon=${ICON}
Terminal=false
Categories=Utility;Emulator;
StartupWMClass=APK Reyiz
StartupNotify=true
EOF
)

DESKTOP_APP="${APP_DIR}/apk-reyiz.desktop"
printf '%s\n' "${CONTENT}" > "${DESKTOP_APP}"
chmod +x "${DESKTOP_APP}"

for dir in "${HOME}/Desktop" "${HOME}/Masaüstü"; do
  if [[ -d "${dir}" ]]; then
    link="${dir}/APK Reyiz.desktop"
    printf '%s\n' "${CONTENT}" > "${link}"
    chmod +x "${link}"
    gio set "${link}" metadata::trusted true 2>/dev/null || true
    echo "Masaüstü: ${link}"
  fi
done

update-desktop-database "${APP_DIR}" 2>/dev/null || true
echo "Menü: ${DESKTOP_APP}"
echo "İkili: ${EXEC}"
