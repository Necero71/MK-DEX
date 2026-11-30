# Desktop app (Tauri 2 + Rust)

The Windows/Linux app is a thin Rust shell around the same web build the browser uses. It replaced Electron in v0.4: the app went from about 100 MB to about 5 MB, and it gained Wi-Fi mode.

## Why Rust does the USB

Tauri draws the UI in the OS webview (WebView2 on Windows, WebKitGTK on Linux). Neither has a usable WebUSB chooser, so the browser's USB path can't work there. Rust takes over instead, through the same plugin interface the Android app uses:

```
UI (src/)  ──  MkUsb / MkTcp interface  ──┬─ Android: Java plugins (android/…/MkUsbPlugin.java, MkTcpPlugin.java)
                                           └─ Desktop: Rust commands  (src-tauri/src/usb.rs, tcp.rs)
```

`src/desktop/bridge.ts` checks whether it's running in Tauri. If it is, it points `MkUsb` and `MkTcp` at the Rust commands, and everything above (`NativeUsb`, `TcpPhone`, Tango, scrcpy) runs unchanged.

| File | Job |
|---|---|
| `src-tauri/src/lib.rs` | Window, single instance (a second launch focuses the first), command wiring |
| `src-tauri/src/usb.rs` | [nusb](https://github.com/kevinmehall/nusb): list ADB devices, open, claim, bulk in/out, plug/unplug events |
| `src-tauri/src/tcp.rs` | tokio TCP sockets for ADB over Wi-Fi; data streams to the UI over an ordered Tauri `Channel` |
| `src-tauri/tauri.conf.json` | Window size, bundle targets (NSIS + MSI), icons |
| `src-tauri/capabilities/default.json` | What the UI may call (events, window fullscreen) |

Payloads cross the bridge as base64, the same as on Android.

## Build

You need [Rust](https://rustup.rs) and Node 22. On Windows you also need the Visual Studio C++ build tools. On Linux you need `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libudev-dev`.

```bash
npm install
npm run desktop:dev     # hot-reloading window
npm run desktop:build   # src-tauri/target/release/bundle/{nsis,msi}/
cargo test --manifest-path src-tauri/Cargo.toml
```

CI (`.github/workflows/windows.yml`) builds three files: a portable `MK-DEX-portable.exe`, the NSIS `-setup.exe` and the `.msi`. It attaches them to `v*` releases.

## Troubleshooting

- **"Couldn't open the phone over USB"**: another program holds ADB. Run `adb kill-server`, and close Android Studio and scrcpy.
- **Windows can't open the phone at all:** the phone's ADB interface needs a **WinUSB** driver (the Google USB Driver, or bind it with Zadig). Chrome's WebUSB had the same rule.
- **Linux permission denied:** add a udev rule for your phone, for example `SUBSYSTEM=="usb", ATTR{idVendor}=="04e8", MODE="0666"` for Samsung.
- **The phone asks "Allow USB debugging?" again:** expected the first time. The desktop app keeps its own ADB key.
- **SmartScreen warning:** the `.exe` isn't code-signed yet. Click **More info → Run anyway**.
