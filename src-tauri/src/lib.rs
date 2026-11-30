//! MK-DEX desktop shell (Tauri 2). The web build in ../dist is the whole UI;
//! Rust adds what a webview can't do: raw USB (ADB) and raw TCP (ADB over Wi-Fi).

mod tcp;
mod usb;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // A second launch just brings the existing window forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }))
        .manage(usb::UsbState::default())
        .manage(tcp::TcpState::default())
        .setup(|app| {
            usb::watch(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            usb::mk_usb_list,
            usb::mk_usb_request_permission,
            usb::mk_usb_open,
            usb::mk_usb_close,
            usb::mk_usb_claim_interface,
            usb::mk_usb_release_interface,
            usb::mk_usb_transfer_in,
            usb::mk_usb_transfer_out,
            tcp::mk_tcp_connect,
            tcp::mk_tcp_start_reading,
            tcp::mk_tcp_write,
            tcp::mk_tcp_close,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MK-DEX");
}
