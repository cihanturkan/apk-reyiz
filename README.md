# APK Reyiz

Linux masaüstü Android emülatör kontrol paneli. Android Emulator + `adb` sarmalanır; APK sürükle-bırak ile kurulur. Veriler `~/.apk-reyiz` altında kalır.

**Durum:** Linux x86_64 için kullanılabilir erken sürüm (0.1). Windows / macOS yok. Ağır IPTV / oyun her bilgisayarda akıcı olmayabilir.

## Son kullanıcı (Linux)

### Gereksinimler

| Şart | Neden |
|------|--------|
| Linux x86_64 (Mint / Ubuntu 22.04+) | Desteklenen platform |
| KVM (`/dev/kvm`, kullanıcı `kvm` grubunda) | Emülatör hızı |
| ~10 GB boş disk (ilk kurulum) | JDK + SDK + system image |
| En az 8 GB RAM (16 GB daha iyi) | Host + emülatör |
| `wmctrl`, `python3-gi` | Tam ekran yan şeridi |

```bash
sudo apt update
sudo apt install -y wmctrl python3-gi gir1.2-gtk-3.0
# KVM:
sudo apt install -y qemu-kvm
sudo usermod -aG kvm "$USER"
# Oturumu kapatıp açın
```

### Kurulum (geliştiriciden / kaynaktan)

```bash
git clone <repo> && cd "003 apk reyiz"
npm install
npm run tauri build
```

Çıktı: `src-tauri/target/release/apk-reyiz` (ve varsa bundle).

```bash
# İkiliyi kalıcı yere koy
mkdir -p ~/.local/bin
cp src-tauri/target/release/apk-reyiz ~/.local/bin/
chmod +x ~/.local/bin/apk-reyiz

# Masaüstü / menü kısayolu
~/.local/bin/apk-reyiz
# Uygulama içinde: «Masaüstü kısayolu»
```

İlk açılışta uygulama **sistem kontrolü** yapar (KVM, disk, RAM). Engelleri giderin → **Kurulumu başlat** (~8–12 GB indirir) → **Başlat**.

### Kullanım

1. APK Reyiz’i açın (otomatik emülatör açıabilir)
2. `.apk` sürükleyip bırakın veya seçin
3. Listeden uygulamayı açın
4. Sağ şerit: ses, ekran görüntüsü, tam ekran, Esc ile çık

## Geliştirme

```bash
sudo apt install -y \
  libwebkit2gtk-4.1-dev librsvg2-dev patchelf build-essential \
  curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev \
  wmctrl python3-gi gir1.2-gtk-3.0

# Rust + Node 20+
npm install
npm run tauri dev
```

## Veri dizini

| Yol | İçerik |
|-----|--------|
| `~/.apk-reyiz/sdk` | Android SDK |
| `~/.apk-reyiz/avd` | AVD + kurulu uygulamalar |
| `~/.apk-reyiz/jdk` | Taşınabilir JDK 17 |
| `~/.apk-reyiz/config.json` | Ayarlar |
| `~/.apk-reyiz/window-sidepanel.py` | Yan araç şeridi |
| `~/.apk-reyiz/logs` | Loglar |

## Bilinen sınırlar

- Play Store yok; GMS isteyen bazı uygulamalar çalışmayabilir
- Zayıf GPU / 8 GB RAM’de video takılabilir
- Yalnızca Linux; Wayland’da tam ekran X11/`wmctrl` ile sınırlı olabilir
- Dağıtılmış “tek tık App Store” paketi henüz yok — release ikilisi + kısayol kullanılır
