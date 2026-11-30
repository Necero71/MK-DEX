//! MkTcp for desktop: raw TCP sockets for ADB over Wi-Fi, mirroring the Android
//! `MkTcpPlugin.java`. Webviews have no raw sockets, so the web build asks Rust.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::State;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;
use tokio::sync::Mutex as AsyncMutex;

/// What the reader task pushes to the webview, in order, over one Channel.
#[derive(Serialize, Clone)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum TcpEvent {
    Data { data: String },
    Closed { error: Option<String> },
}

struct Sock {
    reader: Option<OwnedReadHalf>,
    writer: Arc<AsyncMutex<OwnedWriteHalf>>,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
}

#[derive(Default)]
struct Inner {
    next_id: u32,
    socks: HashMap<u32, Sock>,
}

#[derive(Default)]
pub struct TcpState(Mutex<Inner>);

#[derive(Serialize)]
pub struct Opened {
    id: u32,
}

#[tauri::command]
pub async fn mk_tcp_connect(
    state: State<'_, TcpState>,
    host: String,
    port: u16,
    timeout_ms: Option<u64>,
) -> Result<Opened, String> {
    let wait = Duration::from_millis(timeout_ms.unwrap_or(5000));
    let stream = tokio::time::timeout(wait, TcpStream::connect((host.as_str(), port)))
        .await
        .map_err(|_| format!("Timed out reaching {host}:{port}. Same Wi-Fi? Wireless debugging on?"))?
        .map_err(|e| format!("Couldn't reach {host}:{port} ({e})"))?;
    // ADB packets are small and latency-sensitive (input events).
    let _ = stream.set_nodelay(true);
    let (reader, writer) = stream.into_split();

    let mut inner = state.0.lock().unwrap();
    inner.next_id += 1;
    let id = inner.next_id;
    inner.socks.insert(
        id,
        Sock { reader: Some(reader), writer: Arc::new(AsyncMutex::new(writer)), task: None },
    );
    Ok(Opened { id })
}

#[tauri::command]
pub fn mk_tcp_start_reading(state: State<'_, TcpState>, id: u32, on_event: Channel<TcpEvent>) -> Result<(), String> {
    let mut inner = state.0.lock().unwrap();
    let sock = inner.socks.get_mut(&id).ok_or("Socket is closed")?;
    let mut reader = sock.reader.take().ok_or("Already reading")?;
    sock.task = Some(tauri::async_runtime::spawn(async move {
        let mut buf = vec![0u8; 256 * 1024];
        let error = loop {
            match reader.read(&mut buf).await {
                Ok(0) => break None,
                Ok(n) => {
                    if on_event.send(TcpEvent::Data { data: B64.encode(&buf[..n]) }).is_err() {
                        break None; // webview went away
                    }
                }
                Err(e) => break Some(e.to_string()),
            }
        };
        let _ = on_event.send(TcpEvent::Closed { error });
    }));
    Ok(())
}

#[tauri::command]
pub async fn mk_tcp_write(state: State<'_, TcpState>, id: u32, data: String) -> Result<(), String> {
    let bytes = B64.decode(data).map_err(|e| e.to_string())?;
    let writer = {
        let inner = state.0.lock().unwrap();
        inner.socks.get(&id).ok_or("Socket is closed")?.writer.clone()
    };
    let mut w = writer.lock().await;
    w.write_all(&bytes).await.map_err(|e| format!("Wi-Fi link dropped ({e})"))
}

#[tauri::command]
pub async fn mk_tcp_close(state: State<'_, TcpState>, id: u32) -> Result<(), String> {
    let sock = state.0.lock().unwrap().socks.remove(&id);
    if let Some(sock) = sock {
        if let Some(task) = sock.task {
            task.abort();
        }
        let _ = sock.writer.lock().await.shutdown().await;
    }
    Ok(())
}
