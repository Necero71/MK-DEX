# MK-DEX // Display Link

**Turn any screen into a Samsung DeX display.** Plug your Galaxy into a Windows PC, a Linux box, an Android tablet or an old phone and get the full DeX desktop on that screen, with mouse, keyboard and touch. Use one USB-C cable, or go cable-free over Wi-Fi.

Built by **Mavro Kinetic · #71**.

## Get it

| Display device | Use | Link |
|---|---|---|
| **Windows** | Desktop app (Rust): portable `.exe`, installer or `.msi` | **Actions → Windows EXE** or a `v*` release |
| **Android** tablet / phone | MK-DEX APK | **Actions → Android APK** or a `v*` release |
| Any PC / ChromeOS / Android | Web app in **Chrome or Edge** (installable as a PWA) | GitHub Pages, deployed from `main` |
| Linux | Web app, or build the desktop app ([docs/DESKTOP.md](docs/DESKTOP.md)) | — |
| Firefox / Safari / iOS | ❌ no WebUSB | — |

### What each version can do

| | Web / PWA | Windows app | Android app |
|---|:-:|:-:|:-:|
| USB | ✅ WebUSB | ✅ Rust (nusb) | ✅ Java plugin |
| Wi-Fi | ❌ | ✅ Rust (tokio) | ✅ Java plugin |
| Install needed | No | Yes (~5 MB) | Yes |

## How it works

One UI 8 rebuilt DeX on Android 16's desktop mode, which can run on a **virtual display**. MK-DEX:

1. Talks ADB to the phone over USB or Wi-Fi, using [Tango](https://tangoapp.dev), a TypeScript ADB client.
2. Pushes the open-source [scrcpy](https://github.com/Genymobile/scrcpy) server (v3.3.3) and asks it for a virtual display sized to *this* screen.
3. DeX starts on that display. The phone encodes it (H.264/H.265), MK-DEX decodes it with WebCodecs and draws it full-screen.
4. Mouse, touch, scroll and keyboard input go back to the phone.

No root, and nothing to install on the phone.

## Requirements

- **Phone:** a Galaxy on **One UI 8+** (Android 16). Older One UI can't put DeX on a virtual display.
- **USB debugging on:** Settings → About phone → Software information → tap *Build number* 7×, then Developer options → USB debugging. Accept the RSA prompt and tick *Always allow*.
- **On a PC:** close anything else holding ADB (`adb kill-server`, Android Studio, scrcpy). Only one program can own the USB link.
- **Windows app:** the phone's ADB interface needs a WinUSB driver (Google USB Driver or Zadig). See [troubleshooting](docs/DESKTOP.md#troubleshooting).

## Use

1. Open MK-DEX on the display device.
2. Pick a resolution (**Auto** matches the screen), UI scale and bitrate.
3. Tap **Connect phone**, select it and accept the prompt on the phone. Next time, just tap **Reconnect**.
4. DeX appears. The side toolbar has Back, Home, Recents, type text, fullscreen and disconnect. **F11** toggles fullscreen in the Windows app.

**Reconnect:** auto-reconnect retries a dropped link 5 times (about 30 s). Untick it to switch it off. Drag the toolbar's `⋮` to move it, or tap it to hide the toolbar. Both are remembered.

### Wi-Fi mode (Windows and Android apps)

Browsers can't open raw sockets, so Wi-Fi mode is for the apps only.

1. Plug the phone in and tap **Enable Wi-Fi (needs USB once)**. MK-DEX reads the phone's IP and switches ADB to port 5555.
2. Unplug, then tap **Connect over Wi-Fi**. The IP is remembered.
3. Repeat after the phone reboots or USB debugging is toggled.

- **No router?** Join the phone's hotspot. MK-DEX picks the hotspot address automatically.
- **Laggy?** 5 GHz Wi-Fi works best, or drop to 8 Mbps / 30 fps.
- **Security:** while Wi-Fi ADB is on, anyone on the network can *request* access. The phone still asks before trusting a new key. Rebooting the phone switches it off.

## Repo layout

```
src/                 shared UI + DeX logic (TypeScript), used by all three versions
  main.ts            UI, session lifecycle, auto-reconnect
  dex/               ADB auth → scrcpy virtual display → decode; input; resolution maths
  usb/               picks WebUSB or the native bridge; WebUSB-compatible shim
  net/               ADB over TCP, Wi-Fi enable + IP pick
  desktop/bridge.ts  in the Windows app: routes USB/TCP to Rust
src-tauri/           Windows/Linux desktop app (Rust, Tauri 2) → docs/DESKTOP.md
android/             Android app (Capacitor + Java plugins) → docs/ANDROID.md
tests/               vitest unit tests
public/              PWA manifest + icon
docs/                platform guides, Miracast plan
.github/workflows/   pages.yml (web) · windows.yml (exe) · android.yml (apk)
```

## Develop

```bash
npm install            # also downloads scrcpy-server 3.3.3
npm run dev            # web app on http://localhost:5173
npm test               # TS unit tests
npm run build          # web build → dist/

npm run desktop:dev    # Windows/Linux app (needs Rust) — see docs/DESKTOP.md
npm run android:sync   # Android app — see docs/ANDROID.md
```

Releases: bump the version in `package.json` and `src-tauri/tauri.conf.json`, tag `vX.Y.Z` and push. CI attaches the `.exe`, `.msi` and APK to the release. History is in [CHANGELOG.md](CHANGELOG.md).

## Roadmap

- [x] v0.1: USB mode (web/PWA + Android APK)
- [x] v0.2: Wi-Fi mode in the APK
- [x] v0.3: reconnect, movable toolbar, first Windows app
- [x] v0.4: desktop app rewritten in Rust (Tauri), with Wi-Fi on desktop
- [ ] Code-signed Windows build (Microsoft Store / SignPath)
- [ ] Audio forwarding (Opus → WebAudio)
- [ ] Wi-Fi pairing with no cable at all (Android 11+ Wireless debugging + TLS)
- [ ] **Miracast receiver mode** so the device shows up under DeX → Wireless. See [docs/MIRACAST.md](docs/MIRACAST.md).

## Credits & licence

MIT. Uses [scrcpy](https://github.com/Genymobile/scrcpy) (Apache-2.0) by Genymobile/rom1v, [Tango / ya-webadb](https://github.com/yume-chan/ya-webadb) (MIT) by Simon Chan, [Tauri](https://tauri.app) (MIT/Apache-2.0) and [nusb](https://github.com/kevinmehall/nusb) (MIT/Apache-2.0). Not affiliated with Samsung; "DeX" is a Samsung trademark.
