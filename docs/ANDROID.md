# Android app (Capacitor)

The APK wraps the web build in Capacitor and adds two Java plugins for things a WebView can't do:

| File | Job |
|---|---|
| `android/app/src/main/java/com/mavrokinetic/mkdex/MkUsbPlugin.java` | `UsbManager` ↔ JS: permission dialog, claim, bulk transfers, attach/detach events |
| `android/app/src/main/java/com/mavrokinetic/mkdex/MkTcpPlugin.java` | Raw TCP sockets ↔ JS (ADB over Wi-Fi) |
| `android/app/src/main/java/com/mavrokinetic/mkdex/MainActivity.java` | Registers the plugins |

The UI reaches them through `src/usb/native-usb.ts` (a WebUSB-compatible shim) and `src/net/native-tcp.ts`. The desktop app's Rust code implements the same interface. See [DESKTOP.md](DESKTOP.md).

## Build

```bash
npm install
npm run android:sync   # web build → android/
npm run android:open   # Android Studio → Run
```

CI (`.github/workflows/android.yml`) builds a debug APK on Android changes and on `v*` tags. Download it from **Actions → Android APK** (artifact) or from the release.

## USB host tips

- The display device must be the USB **host**. If it doesn't see the phone: swipe down → USB notification → *USB controlled by: this device*.
- A USB-C OTG adapter helps on devices that won't switch roles.
