//! Picket tray app: a menu-bar icon and a popover for answering coding-agent prompts.
//!
//! UI contract (docs/contracts-phase1.md "UI app"): command `snapshot() -> Snapshot`,
//! command `respond(requestId, decision)`, event `picket://message` carrying a protocol
//! `Message`.

pub mod daemon;
pub mod notify;
pub mod tray;

use std::sync::Arc;
use std::time::Duration;

use daemon::{DaemonClient, MockDaemonClient, Snapshot};
use notify::Notifier;
use picket_protocol::Decision;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::broadcast::error::RecvError;
use tray::{PopoverState, TrayModel, WINDOW_LABEL};

/// Event that carries one protocol `Message` to the webview.
pub const MESSAGE_EVENT: &str = "picket://message";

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

    loop {
        let msg = match rx.recv().await {
            Ok(msg) => msg,
            Err(RecvError::Lagged(_)) => {
                // We missed messages: resync everyone from a fresh snapshot.
                match client.snapshot().await {
                    Ok(snap) => snap.into_message(),
                    Err(_) => continue,
                }
            }
            Err(RecvError::Closed) => {
                model.connected = false;
                tray::refresh(&app, &model);
                return;
            }
        };
        let _ = app.emit(MESSAGE_EVENT, &msg);
        model.apply(&msg);
        tray::refresh(&app, &model);
        if let Some(note) = notifier.check(&msg) {
            notify(&app, &note);
        }
    }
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

            // TODO(lead): real picket-ipc client (see daemon.rs). Replace the mock here.
            let mock = Arc::new(MockDaemonClient::with_demo());
            tauri::async_runtime::spawn(mock.clone().play_demo(Duration::from_secs(20)));
            let client: Arc<dyn DaemonClient> = mock;
            app.manage(Client(client.clone()));

            tray::create(app.handle(), &TrayModel::default())?;
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(forward(handle, client));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
