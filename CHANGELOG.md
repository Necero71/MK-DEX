# Changelog

## v0.4.0 — Rust desktop app

- The desktop app moved from Electron to **Tauri 2 + Rust**. It's about 5 MB instead of about 100 MB.
- USB (nusb) and TCP (tokio) run in Rust, so **Wi-Fi mode now works on the desktop app**.
- Windows builds: a portable `.exe`, an NSIS installer and an MSI.
- Repo tidy-up: per-platform docs in `docs/`, CI path filters updated, Capacitor template tests removed.

## v0.3.0 — Reconnect + Windows app

- One-tap **Reconnect** to the last phone, and auto-reconnect with backoff.
- Draggable, collapsible toolbar that remembers where you left it.
- First Windows `.exe` (Electron).

## v0.2.0 — Wi-Fi mode

- ADB over TCP in the Android app: enable it once over USB, then go cable-free.

## v0.1.0 — USB mode

- Web/PWA plus Android APK: DeX on a scrcpy virtual display over USB.
