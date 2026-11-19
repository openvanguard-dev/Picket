//! Picket tray app: a menu-bar icon and a popover for answering coding-agent prompts.
//!
//! UI contract (docs/contracts-phase1.md "UI app"): command `snapshot() -> Snapshot`,
//! command `respond(requestId, decision)`, event `picket://message` carrying a protocol
//! `Message`, and event `picket://connection` carrying `{connected: bool}`.

pub mod daemon;
pub mod ipc_client;
pub mod launcher;
pub mod notify;
pub mod tray;

use std::sync::Arc;
use std::time::Duration;

use daemon::{DaemonClient, MockDaemonClient, Snapshot};
use ipc_client::IpcDaemonClient;
use notify::Notifier;
use picket_protocol::Decision;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::broadcast::error::RecvError;
use tray::{PopoverState, TrayModel, WINDOW_LABEL};

/// Event that carries one protocol `Message` to the webview.
pub const MESSAGE_EVENT: &str = "picket://message";
/// Event that tells the webview whether the daemon is reachable: `{"connected": bool}`.
pub const CONNECTION_EVENT: &str = "picket://connection";

/// The daemon client, shared by the commands and the forwarder.
struct Client(Arc<dyn DaemonClient>);

#[tauri::command]
async fn snapshot(client: State<'_, Client>) -> Result<Snapshot, String> {
    client.0.snapshot().await
}

#[tauri::command]
async fn respond(
    client: State<'_, Client>,
    request_id: String,
    decision: Decision,
) -> Result<(), String> {
    client.0.respond(request_id, decision).await
}

/// Forwards daemon messages to the webview, keeps the tray glyph current and raises
/// notifications.
async fn forward(app: AppHandle, client: Arc<dyn DaemonClient>) {
    // Subscribe before taking the snapshot so nothing falls in between.
    let mut rx = client.subscribe();
    let mut model = match client.snapshot().await {
        Ok(snap) => TrayModel::from_snapshot(&snap),
        Err(_) => TrayModel::default(),
    };
    tray::refresh(&app, &model);
    let mut notifier = Notifier::default();

    let mut connection = client.connection();
    let mut watching_connection = true;

    loop {
        let msg = tokio::select! {
            received = rx.recv() => match received {
                Ok(msg) => msg,
                Err(RecvError::Lagged(_)) => {
                    // We missed messages: resync everyone from a fresh snapshot.
                    match client.snapshot().await {
                        Ok(snap) => snap.into_message(),
                        Err(_) => continue,
                    }
                }
                Err(RecvError::Closed) => return,
            },
            changed = connection.changed(), if watching_connection => {
                if changed.is_err() {
                    // The client never reports connection changes (the demo).
                    watching_connection = false;
                    continue;
                }
                let connected = *connection.borrow_and_update();
                let _ = app.emit(CONNECTION_EVENT, serde_json::json!({ "connected": connected }));
                model.connected = connected;
                tray::refresh(&app, &model);
                continue;
            }
        };
        tray::trace(&format!("forward to webview: {}", message_type(&msg)));
        let _ = app.emit(MESSAGE_EVENT, &msg);
        model.apply(&msg);
        tray::refresh(&app, &model);
        if let Some(note) = notifier.check(&msg) {
            notify(&app, &note);
        }
    }
}

fn message_type(msg: &picket_protocol::Message) -> String {
    serde_json::to_value(msg)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_owned))
        .unwrap_or_default()
}

fn notify(app: &AppHandle, note: &notify::Note) {
    // The popover is open and has the user's attention: no need to ping them.
    let focused = app
        .get_webview_window(WINDOW_LABEL)
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    if focused && tray::popover_visible(app) {
        return;
    }
    let _ = app
        .notification()
        .builder()
        .title(&note.title)
        .body(&note.body)
        .show();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_positioner::init())
        .manage(PopoverState::default())
        .invoke_handler(tauri::generate_handler![snapshot, respond])
        .on_window_event(|window, event| {
            if window.label() == WINDOW_LABEL {
                tray::trace(&format!("window event: {event:?}"));
                match event {
                    // A popover closes when it loses focus.
                    WindowEvent::Focused(false) => tray::hide_popover(window.app_handle()),
                    // Closing hides; the app lives in the menu bar.
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        tray::hide_popover(window.app_handle());
                    }
                    _ => {}
                }
            }
        })
        .setup(|app| {
            // Menu-bar only: no Dock icon, no app switcher entry.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // The real daemon by default; `PICKET_DEMO=1` shows scripted demo data instead.
            let client: Arc<dyn DaemonClient> = if std::env::var_os("PICKET_DEMO").is_some() {
                let mock = Arc::new(MockDaemonClient::with_demo());
                tauri::async_runtime::spawn(mock.clone().play_demo(Duration::from_secs(20)));
                mock
            } else {
                let socket = picket_ipc::default_socket_path();
                // Start the daemon if nobody has; the client reconnects until it is up.
                launcher::ensure_daemon(&socket, &picket_ipc::picket_home());
                IpcDaemonClient::spawn(socket)
            };
            app.manage(Client(client.clone()));

            tray::create(app.handle(), &TrayModel::default())?;
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(forward(handle, client));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
