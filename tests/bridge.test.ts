import { beforeEach, describe, expect, it, vi } from "vitest";

const calls: Array<[string, unknown]> = [];
const channels: Array<{ onmessage?: (m: unknown) => void }> = [];

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (cmd: string, args?: unknown) => {
    calls.push([cmd, args]);
    if (cmd === "mk_tcp_connect") return { id: 7 };
    return undefined;
  }),
  Channel: class {
    onmessage?: (m: unknown) => void;
    constructor() { channels.push(this); }
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import { isTauri, tauriTcp, tauriUsb } from "../src/desktop/bridge";

beforeEach(() => { calls.length = 0; channels.length = 0; });

describe("desktop bridge", () => {
  it("is off outside Tauri", () => {
    expect(isTauri()).toBe(false);
  });

  it("maps MkUsb calls onto the Rust commands with camelCase args", async () => {
    const usb = tauriUsb();
    await usb.transferIn({ deviceId: 1, endpointNumber: 2, length: 24 });
    await usb.claimInterface({ deviceId: 1, interfaceNumber: 0 });
    expect(calls).toEqual([
      ["mk_usb_transfer_in", { deviceId: 1, endpointNumber: 2, length: 24 }],
      ["mk_usb_claim_interface", { deviceId: 1, interfaceNumber: 0 }],
    ]);
  });

  it("fans TCP channel messages out to data/closed listeners in order", async () => {
    const tcp = tauriTcp();
    const seen: string[] = [];
    await tcp.addListener("data", ({ id, data }) => seen.push(`${id}:${data}`));
    await tcp.addListener("closed", ({ id, error }) => seen.push(`${id}:closed:${error ?? ""}`));

    const { id } = await tcp.connect({ host: "192.168.0.12", port: 5555 });
    await tcp.startReading({ id });
    expect(calls.at(-1)?.[0]).toBe("mk_tcp_start_reading");

    const ch = channels[0];
    ch.onmessage?.({ event: "data", data: "QQ==" });
    ch.onmessage?.({ event: "data", data: "Qg==" });
    ch.onmessage?.({ event: "closed", error: null });
    expect(seen).toEqual(["7:QQ==", "7:Qg==", "7:closed:"]);
  });
});
