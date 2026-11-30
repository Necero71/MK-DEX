/**
 * Desktop (Tauri) stand-ins for the Android MkUsb / MkTcp Capacitor plugins.
 *
 * Same method names, arguments and base64 payloads, so NativeUsb, TcpPhone and
 * everything above them run unchanged. The work happens in Rust: src-tauri/src/usb.rs
 * and src-tauri/src/tcp.rs.
 */
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { PluginListenerHandle } from "@capacitor/core";
import type { MkUsbPlugin } from "../usb/native-usb";
import type { MkTcpPlugin } from "../net/native-tcp";

/** True inside the MK-DEX desktop app. */
export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function handle(unlisten: Promise<() => void>): PluginListenerHandle {
  return { remove: async () => (await unlisten)() };
}

export function tauriUsb(): MkUsbPlugin {
  return {
    list: () => invoke("mk_usb_list"),
    requestPermission: (o) => invoke("mk_usb_request_permission", o),
    open: (o) => invoke("mk_usb_open", o),
    close: (o) => invoke("mk_usb_close", o),
    claimInterface: (o) => invoke("mk_usb_claim_interface", o),
    releaseInterface: (o) => invoke("mk_usb_release_interface", o),
    transferIn: (o) => invoke("mk_usb_transfer_in", o),
    transferOut: (o) => invoke("mk_usb_transfer_out", o),
    addListener: async (event, cb) =>
      handle(listen<{ deviceId: number }>(`mkusb:${event}`, (e) => cb(e.payload))),
  };
}

type TcpEvent = { event: "data"; data: string } | { event: "closed"; error?: string | null };
type DataCb = (e: { id: number; data: string }) => void;
type ClosedCb = (e: { id: number; error?: string }) => void;

export function tauriTcp(): MkTcpPlugin {
  const onData = new Set<DataCb>();
  const onClosed = new Set<ClosedCb>();

  return {
    connect: (o) => invoke("mk_tcp_connect", o),
    // One ordered Channel per socket; fan it out to the plugin-style listeners.
    startReading: ({ id }) => {
      const channel = new Channel<TcpEvent>();
      channel.onmessage = (m) => {
        if (m.event === "data") onData.forEach((cb) => cb({ id, data: m.data }));
        else onClosed.forEach((cb) => cb({ id, error: m.error ?? undefined }));
      };
      return invoke("mk_tcp_start_reading", { id, onEvent: channel });
    },
    write: (o) => invoke("mk_tcp_write", o),
    close: (o) => invoke("mk_tcp_close", o),
    addListener: (async (event: "data" | "closed", cb: DataCb | ClosedCb) => {
      const set = (event === "data" ? onData : onClosed) as Set<typeof cb>;
      set.add(cb);
      return { remove: async () => void set.delete(cb) };
    }) as MkTcpPlugin["addListener"],
  };
}

/**
 * Element fullscreen only fills the webview; make the window follow it,
 * and give F11 the same job it had in the Electron build.
 */
export async function syncWindowFullscreen(): Promise<void> {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  document.addEventListener("fullscreenchange", () => {
    void win.setFullscreen(!!document.fullscreenElement).catch(() => {});
  });
  window.addEventListener("keydown", (e) => {
    if (e.code !== "F11") return;
    e.preventDefault();
    void win.isFullscreen().then((on) => win.setFullscreen(!on)).catch(() => {});
  });
}
