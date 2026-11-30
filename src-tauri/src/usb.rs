//! MkUsb for desktop: the same command surface as the Android `MkUsbPlugin.java`,
//! backed by `nusb` (pure Rust; WinUSB on Windows, usbfs on Linux, IOKit on macOS).
//!
//! WebView2 / WebKitGTK have no usable WebUSB chooser, so the web build talks to the
//! phone through these commands instead (see `src/desktop/bridge.ts`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use futures_lite::StreamExt;
use nusb::descriptors::TransferType;
use nusb::transfer::{Buffer, Bulk, Direction, In, Out};
use nusb::{DeviceId, DeviceInfo};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{watch, Mutex as AsyncMutex};

/// ADB's USB interface: vendor-specific class, subclass 0x42, protocol 1.
pub fn is_adb(class: u8, subclass: u8, protocol: u8) -> bool {
    class == 0xff && subclass == 0x42 && protocol == 1
}

/// nusb wants IN transfers sized to whole packets; WebUSB callers don't care.
pub fn round_to_packets(len: usize, packet: usize) -> usize {
    let packet = packet.max(1);
    len.max(1).div_ceil(packet) * packet
}

// ---------- JSON shapes (match NativeDeviceInfo in src/usb/native-usb.ts) ----------

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EndpointJson {
    endpoint_number: u8,
    direction: &'static str,
    packet_size: usize,
    #[serde(rename = "type")]
    kind: &'static str,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AlternateJson {
    alternate_setting: u8,
    interface_class: u8,
    interface_subclass: u8,
    interface_protocol: u8,
    endpoints: Vec<EndpointJson>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct InterfaceJson {
    interface_number: u8,
    alternates: Vec<AlternateJson>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ConfigurationJson {
    configuration_value: u8,
    interfaces: Vec<InterfaceJson>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DeviceJson {
    device_id: u32,
    vendor_id: u16,
    product_id: u16,
    product_name: Option<String>,
    manufacturer_name: Option<String>,
    serial_number: Option<String>,
    /// Desktop has no per-device prompt: "permission" means we managed to open it.
    has_permission: bool,
    configurations: Vec<ConfigurationJson>,
}

#[derive(Serialize)]
pub struct DeviceList {
    devices: Vec<DeviceJson>,
}

#[derive(Serialize)]
pub struct Granted {
    granted: bool,
}

#[derive(Serialize)]
pub struct InData {
    data: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutResult {
    bytes_written: usize,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct DeviceEvent {
    device_id: u32,
}

// ---------- state ----------

type InEp = Arc<AsyncMutex<nusb::Endpoint<Bulk, In>>>;
type OutEp = Arc<AsyncMutex<nusb::Endpoint<Bulk, Out>>>;

struct Open {
    device: nusb::Device,
    interfaces: HashMap<u8, nusb::Interface>,
    ins: HashMap<u8, InEp>,
    outs: HashMap<u8, OutEp>,
    /// Flipped to true on close/detach so parked transfers give up.
    closing: watch::Sender<bool>,
}

struct Entry {
    info: DeviceInfo,
    open: Option<Open>,
}

#[derive(Default)]
struct Inner {
    next_id: u32,
    ids: HashMap<DeviceId, u32>,
    entries: HashMap<u32, Entry>,
}

#[derive(Default)]
pub struct UsbState(Mutex<Inner>);

impl Inner {
    fn id_for(&mut self, info: &DeviceInfo) -> u32 {
        if let Some(id) = self.ids.get(&info.id()) {
            return *id;
        }
        self.next_id += 1;
        self.ids.insert(info.id(), self.next_id);
        self.next_id
    }

    fn drop_device(&mut self, id: u32) {
        if let Some(entry) = self.entries.get_mut(&id) {
            if let Some(open) = entry.open.take() {
                let _ = open.closing.send(true);
            }
        }
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn has_adb_interface(info: &DeviceInfo) -> bool {
    info.interfaces()
        .any(|i| is_adb(i.class(), i.subclass(), i.protocol()))
}

fn describe(device: &nusb::Device) -> Vec<ConfigurationJson> {
    let Ok(config) = device.active_configuration() else {
        return Vec::new();
    };
    let interfaces = config
        .interfaces()
        .map(|group| InterfaceJson {
            interface_number: group.interface_number(),
            alternates: group
                .alt_settings()
                .map(|alt| AlternateJson {
                    alternate_setting: alt.alternate_setting(),
                    interface_class: alt.class(),
                    interface_subclass: alt.subclass(),
                    interface_protocol: alt.protocol(),
                    endpoints: alt
                        .endpoints()
                        .map(|ep| EndpointJson {
                            endpoint_number: ep.address() & 0x0f,
                            direction: if ep.direction() == Direction::In { "in" } else { "out" },
                            packet_size: ep.max_packet_size(),
                            kind: match ep.transfer_type() {
                                TransferType::Bulk => "bulk",
                                TransferType::Interrupt => "interrupt",
                                TransferType::Isochronous => "isochronous",
                                TransferType::Control => "control",
                            },
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    vec![ConfigurationJson { configuration_value: config.configuration_value(), interfaces }]
}

/// Interfaces as seen without opening the device (no endpoints yet).
fn describe_unopened(info: &DeviceInfo) -> Vec<ConfigurationJson> {
    vec![ConfigurationJson {
        configuration_value: 1,
        interfaces: info
            .interfaces()
            .map(|i| InterfaceJson {
                interface_number: i.interface_number(),
                alternates: vec![AlternateJson {
                    alternate_setting: 0,
                    interface_class: i.class(),
                    interface_subclass: i.subclass(),
                    interface_protocol: i.protocol(),
                    endpoints: Vec::new(),
                }],
            })
            .collect(),
    }]
}

fn to_json(id: u32, entry: &Entry) -> DeviceJson {
    let info = &entry.info;
    DeviceJson {
        device_id: id,
        vendor_id: info.vendor_id(),
        product_id: info.product_id(),
        product_name: info.product_string().map(str::to_owned),
        manufacturer_name: info.manufacturer_string().map(str::to_owned),
        serial_number: info.serial_number().map(str::to_owned),
        has_permission: entry.open.is_some(),
        configurations: match &entry.open {
            Some(open) => describe(&open.device),
            None => describe_unopened(info),
        },
    }
}

const OPEN_HINT: &str = "Couldn't open the phone over USB. Close adb, Android Studio or scrcpy (they hold the ADB interface). \
On Windows the phone's ADB interface also needs a WinUSB driver (Google USB Driver, or Zadig).";

/// Open the device if we haven't yet. The lock is not held across the await.
async fn ensure_open(state: &UsbState, id: u32) -> Result<(), String> {
    let info = {
        let inner = state.0.lock().unwrap();
        let entry = inner.entries.get(&id).ok_or("No such USB device (unplugged?)")?;
        if entry.open.is_some() {
            return Ok(());
        }
        entry.info.clone()
    };
    let device = info.open().await.map_err(|e| format!("{OPEN_HINT} ({e})"))?;
    let mut inner = state.0.lock().unwrap();
    let entry = inner.entries.get_mut(&id).ok_or("USB device went away while opening")?;
    if entry.open.is_none() {
        entry.open = Some(Open {
            device,
            interfaces: HashMap::new(),
            ins: HashMap::new(),
            outs: HashMap::new(),
            closing: watch::channel(false).0,
        });
    }
    Ok(())
}

/// Resolves once the device is closed or unplugged. (Drops the watch guard
/// before returning so the command future stays `Send`.)
async fn closed(rx: &mut watch::Receiver<bool>) {
    let _ = rx.wait_for(|c| *c).await.map(|_| ());
}

// ---------- commands ----------

#[tauri::command]
pub async fn mk_usb_list(state: State<'_, UsbState>) -> Result<DeviceList, String> {
    let found: Vec<DeviceInfo> = nusb::list_devices().await.map_err(err)?.filter(has_adb_interface).collect();

    let ids: Vec<u32> = {
        let mut inner = state.0.lock().unwrap();
        let present: Vec<DeviceId> = found.iter().map(DeviceInfo::id).collect();
        // Forget devices that are gone.
        let gone: Vec<u32> = inner
            .ids
            .iter()
            .filter(|(dev, _)| !present.contains(dev))
            .map(|(_, id)| *id)
            .collect();
        for id in gone {
            inner.drop_device(id);
            inner.entries.remove(&id);
            inner.ids.retain(|_, v| *v != id);
        }
        found
            .into_iter()
            .map(|info| {
                let id = inner.id_for(&info);
                inner.entries.entry(id).or_insert(Entry { info, open: None });
                id
            })
            .collect()
    };

    // Desktop has no USB permission prompt, so try to open each ADB device now:
    // that's what turns `hasPermission` on and fills in the endpoints.
    for id in &ids {
        let _ = ensure_open(&state, *id).await;
    }

    let inner = state.0.lock().unwrap();
    let devices = ids.iter().filter_map(|id| inner.entries.get(id).map(|e| to_json(*id, e))).collect();
    Ok(DeviceList { devices })
}

#[tauri::command]
pub async fn mk_usb_request_permission(state: State<'_, UsbState>, device_id: u32) -> Result<Granted, String> {
    ensure_open(&state, device_id).await?;
    Ok(Granted { granted: true })
}

#[tauri::command]
pub async fn mk_usb_open(state: State<'_, UsbState>, device_id: u32) -> Result<(), String> {
    ensure_open(&state, device_id).await
}

#[tauri::command]
pub fn mk_usb_close(state: State<'_, UsbState>, device_id: u32) {
    state.0.lock().unwrap().drop_device(device_id);
}

#[tauri::command]
pub async fn mk_usb_claim_interface(
    state: State<'_, UsbState>,
    device_id: u32,
    interface_number: u8,
) -> Result<(), String> {
    ensure_open(&state, device_id).await?;
    let device = {
        let inner = state.0.lock().unwrap();
        let open = inner.entries.get(&device_id).and_then(|e| e.open.as_ref()).ok_or("Device not open")?;
        if open.interfaces.contains_key(&interface_number) {
            return Ok(());
        }
        open.device.clone()
    };
    #[cfg(target_os = "linux")]
    let claimed = device.detach_and_claim_interface(interface_number).await;
    #[cfg(not(target_os = "linux"))]
    let claimed = device.claim_interface(interface_number).await;
    let iface = claimed.map_err(|e| format!("Couldn't claim the ADB interface — is adb running? ({e})"))?;

    let mut inner = state.0.lock().unwrap();
    let open = inner.entries.get_mut(&device_id).and_then(|e| e.open.as_mut()).ok_or("Device closed")?;
    open.interfaces.insert(interface_number, iface);
    Ok(())
}

#[tauri::command]
pub fn mk_usb_release_interface(state: State<'_, UsbState>, device_id: u32, interface_number: u8) {
    let mut inner = state.0.lock().unwrap();
    if let Some(open) = inner.entries.get_mut(&device_id).and_then(|e| e.open.as_mut()) {
        if let Some(iface) = open.interfaces.remove(&interface_number) {
            // Endpoints on this interface hold clones of it; drop them too.
            let addrs: Vec<u8> = iface
                .descriptor()
                .map(|d| d.endpoints().map(|e| e.address()).collect())
                .unwrap_or_default();
            for a in addrs {
                open.ins.remove(&(a & 0x0f));
                open.outs.remove(&(a & 0x0f));
            }
        }
    }
}

/// Find the claimed interface that owns `address` and open the endpoint once.
fn endpoint<T: Clone>(
    open: &mut Open,
    number: u8,
    address: u8,
    pick: impl Fn(&mut Open) -> &mut HashMap<u8, T>,
    make: impl Fn(&nusb::Interface, u8) -> Result<T, nusb::Error>,
) -> Result<T, String> {
    if let Some(ep) = pick(open).get(&number) {
        return Ok(ep.clone());
    }
    let iface = open
        .interfaces
        .values()
        .find(|i| i.descriptor().is_some_and(|d| d.endpoints().any(|e| e.address() == address)))
        .ok_or_else(|| format!("Endpoint {address:#04x} isn't on a claimed interface"))?
        .clone();
    let ep = make(&iface, address).map_err(err)?;
    pick(open).insert(number, ep.clone());
    Ok(ep)
}

#[tauri::command]
pub async fn mk_usb_transfer_in(
    state: State<'_, UsbState>,
    device_id: u32,
    endpoint_number: u8,
    length: usize,
) -> Result<InData, String> {
    let (ep, mut closing) = {
        let mut inner = state.0.lock().unwrap();
        let open = inner.entries.get_mut(&device_id).and_then(|e| e.open.as_mut()).ok_or("Device not open")?;
        let ep = endpoint(open, endpoint_number, endpoint_number | 0x80, |o| &mut o.ins, |i, a| {
            i.endpoint::<Bulk, In>(a).map(|e| Arc::new(AsyncMutex::new(e)))
        })?;
        (ep, open.closing.subscribe())
    };

    let mut ep = ep.lock().await;
    let size = round_to_packets(length, ep.max_packet_size());
    ep.submit(Buffer::new(size));
    let done = tokio::select! {
        c = ep.next_complete() => c,
        _ = closed(&mut closing) => {
            ep.cancel_all();
            ep.next_complete().await
        }
    };
    let actual = done.actual_len;
    done.status.map_err(|e| format!("USB read failed: {e}"))?;
    let mut bytes = done.buffer.into_vec();
    bytes.truncate(actual);
    Ok(InData { data: B64.encode(bytes) })
}

#[tauri::command]
pub async fn mk_usb_transfer_out(
    state: State<'_, UsbState>,
    device_id: u32,
    endpoint_number: u8,
    data: String,
) -> Result<OutResult, String> {
    let bytes = B64.decode(data).map_err(err)?;
    let (ep, mut closing) = {
        let mut inner = state.0.lock().unwrap();
        let open = inner.entries.get_mut(&device_id).and_then(|e| e.open.as_mut()).ok_or("Device not open")?;
        let ep = endpoint(open, endpoint_number, endpoint_number & 0x0f, |o| &mut o.outs, |i, a| {
            i.endpoint::<Bulk, Out>(a).map(|e| Arc::new(AsyncMutex::new(e)))
        })?;
        (ep, open.closing.subscribe())
    };

    let mut ep = ep.lock().await;
    ep.submit(Buffer::from(bytes));
    let done = tokio::select! {
        c = ep.next_complete() => c,
        _ = closed(&mut closing) => {
            ep.cancel_all();
            ep.next_complete().await
        }
    };
    done.status.map_err(|e| format!("USB write failed: {e}"))?;
    Ok(OutResult { bytes_written: done.actual_len })
}

/// Plug/unplug events → "mkusb:attached" / "mkusb:detached", like the Android plugin.
pub fn watch(app: AppHandle) {
    let Ok(mut events) = nusb::watch_devices() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        while let Some(event) = events.next().await {
            let state = app.state::<UsbState>();
            match event {
                nusb::hotplug::HotplugEvent::Connected(info) => {
                    if has_adb_interface(&info) {
                        let id = state.0.lock().unwrap().id_for(&info);
                        let _ = app.emit("mkusb:attached", DeviceEvent { device_id: id });
                    }
                }
                nusb::hotplug::HotplugEvent::Disconnected(dev) => {
                    let id = {
                        let mut inner = state.0.lock().unwrap();
                        let id = inner.ids.remove(&dev);
                        if let Some(id) = id {
                            inner.drop_device(id);
                            inner.entries.remove(&id);
                        }
                        id
                    };
                    if let Some(id) = id {
                        let _ = app.emit("mkusb:detached", DeviceEvent { device_id: id });
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adb_interface_matches_only_ff_42_01() {
        assert!(is_adb(0xff, 0x42, 1));
        assert!(!is_adb(0xff, 0x42, 3)); // fastboot
        assert!(!is_adb(0x08, 0x06, 0x50)); // mass storage
    }

    #[test]
    fn in_transfers_round_up_to_whole_packets() {
        assert_eq!(round_to_packets(24, 512), 512);
        assert_eq!(round_to_packets(512, 512), 512);
        assert_eq!(round_to_packets(513, 512), 1024);
        assert_eq!(round_to_packets(0, 64), 64);
        assert_eq!(round_to_packets(10, 0), 10);
    }
}
