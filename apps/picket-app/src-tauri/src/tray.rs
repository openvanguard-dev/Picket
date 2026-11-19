//! Menu-bar icon: which template glyph to show, its accessibility title, and the
//! popover toggle (spec/ui-guidelines.md §8).
//!
//! The PNGs in `icons/tray/` are rendered from `design/pip/menubar/*.svg` with
//! `sips -s format png -Z 22|44 <glyph>.svg --out icons/tray/<glyph>[@2x].png`
//! (macOS ImageIO keeps the alpha; black plus alpha only). The @2x (44 px) files are
//! loaded; macOS scales them to the menu-bar height and tints them as templates.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use picket_protocol::{Message, SessionState};
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_positioner::{Position, WindowExt};

use crate::daemon::Snapshot;

pub const TRAY_ID: &str = "picket";
pub const WINDOW_LABEL: &str = "main";

/// A click on the tray icon blurs (and so hides) an open popover just before the click
/// event arrives. Ignore a "show" this soon after a hide, so the click closes it.
const REOPEN_GUARD: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    /// Sessions are running and nothing needs the user.
    Idle,
    /// At least one request is waiting (dot badge).
    Attention,
    /// No live sessions.
    Sleeping,
    /// Offline: the sleeping glyph at 50 % opacity.
    SleepingDim,
}

/// What the tray needs to know, kept from the same message stream the UI gets.
#[derive(Debug, Default)]
pub struct TrayModel {
    pub connected: bool,
    sessions: HashMap<(String, String), SessionState>,
    pending: HashSet<String>,
}

impl TrayModel {
    pub fn from_snapshot(snap: &Snapshot) -> Self {
        let mut m = Self::default();
        m.reset(snap);
        m
    }

    pub fn reset(&mut self, snap: &Snapshot) {
        self.connected = true;
        self.sessions = snap
            .sessions
            .iter()
            .filter(|s| s.state != SessionState::Ended)
            .map(|s| ((s.session.agent.clone(), s.session.id.clone()), s.state))
            .collect();
        self.pending = snap.pending.iter().map(|r| r.id.clone()).collect();
    }

    pub fn apply(&mut self, msg: &Message) {
        match msg {
            Message::Snapshot { sessions, pending } => self.reset(&Snapshot {
                sessions: sessions.clone(),
                pending: pending.clone(),
            }),
            Message::SessionUpdated { session } => {
                let key = (session.session.agent.clone(), session.session.id.clone());
                if session.state == SessionState::Ended {
                    self.sessions.remove(&key);
                } else {
                    self.sessions.insert(key, session.state);
                }
            }
            Message::RequestAdded { request } => {
                self.pending.insert(request.id.clone());
            }
            Message::RequestResolved { request_id, .. } => {
                self.pending.remove(request_id);
            }
            _ => {}
        }
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn glyph(&self) -> Glyph {
        if !self.connected {
            Glyph::SleepingDim
        } else if !self.pending.is_empty() {
            Glyph::Attention
        } else if self.sessions.is_empty() {
            Glyph::Sleeping
        } else {
            Glyph::Idle
        }
    }

    /// Accessibility title, e.g. "Picket: 1 needs your OK".
    pub fn tooltip(&self) -> String {
        match self.glyph() {
            Glyph::SleepingDim => "Picket is offline".into(),
            Glyph::Attention => format!("Picket: {} needs your OK", self.pending.len()),
            Glyph::Sleeping => "Picket: no sessions".into(),
            Glyph::Idle => "Picket: watching".into(),
        }
    }
}

fn image(glyph: Glyph) -> Image<'static> {
    match glyph {
        Glyph::Idle => tauri::include_image!("icons/tray/idle@2x.png"),
        Glyph::Attention => tauri::include_image!("icons/tray/attention@2x.png"),
        Glyph::Sleeping => tauri::include_image!("icons/tray/sleeping@2x.png"),
        Glyph::SleepingDim => {
            let src = tauri::include_image!("icons/tray/sleeping@2x.png");
            let mut rgba = src.rgba().to_vec();
            rgba.as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|px| px[3] /= 2);
            Image::new_owned(rgba, src.width(), src.height())
        }
    }
}

/// Builds the tray icon. A left click toggles the popover under it.
pub fn create<R: Runtime>(app: &AppHandle<R>, model: &TrayModel) -> tauri::Result<TrayIcon<R>> {
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(image(model.glyph()))
        .icon_as_template(true)
        .tooltip(model.tooltip())
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            let app = tray.app_handle();
            tauri_plugin_positioner::on_tray_event(app, &event);
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_popover(app);
            }
        })
        .build(app)
}

/// Swaps the glyph and title to match the model.
pub fn refresh<R: Runtime>(app: &AppHandle<R>, model: &TrayModel) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_icon(Some(image(model.glyph())));
        // macOS can drop the template flag when the image changes.
        let _ = tray.set_icon_as_template(true);
        let _ = tray.set_tooltip(Some(model.tooltip()));
    }
}

/// When the popover was last hidden (see [`REOPEN_GUARD`]).
#[derive(Default)]
pub struct PopoverState {
    hidden_at: Mutex<Option<Instant>>,
}

/// Hides the popover and remembers when.
pub fn hide_popover<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
        let _ = win.hide();
    }
    if let Some(state) = app.try_state::<PopoverState>() {
        *state.hidden_at.lock().expect("popover state poisoned") = Some(Instant::now());
    }
}

pub fn popover_visible<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(WINDOW_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

fn toggle_popover<R: Runtime>(app: &AppHandle<R>) {
    let Some(win) = app.get_webview_window(WINDOW_LABEL) else {
        return;
    };
    if win.is_visible().unwrap_or(false) {
        hide_popover(app);
        return;
    }
    let just_hidden = app
        .try_state::<PopoverState>()
        .and_then(|s| *s.hidden_at.lock().expect("popover state poisoned"))
        .is_some_and(|t| t.elapsed() < REOPEN_GUARD);
    if just_hidden {
        return;
    }
    // Centred under the tray icon, kept on screen near the display edges.
    let _ = win.move_window_constrained(Position::TrayCenter);
    let _ = win.show();
    let _ = win.set_focus();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::demo_snapshot;
    use picket_protocol::{Resolution, SessionView};

    #[test]
    fn glyph_follows_pending_sessions_and_connection() {
        let mut m = TrayModel::default();
        assert_eq!(m.glyph(), Glyph::SleepingDim);
        assert_eq!(m.tooltip(), "Picket is offline");

        let mut snap = demo_snapshot(0);
        m = TrayModel::from_snapshot(&snap);
        assert_eq!(m.glyph(), Glyph::Attention);
        assert_eq!(m.tooltip(), "Picket: 2 needs your OK");

        for id in ["req-question-web", "req-permission-api"] {
            m.apply(&Message::RequestResolved {
                request_id: id.into(),
                resolution: Resolution::Allowed,
                reason: None,
            });
        }
        assert_eq!(m.glyph(), Glyph::Idle);
        assert_eq!(m.tooltip(), "Picket: watching");

        for s in snap.sessions.iter_mut() {
            s.state = SessionState::Ended;
            m.apply(&Message::SessionUpdated { session: s.clone() });
        }
        assert_eq!(m.glyph(), Glyph::Sleeping);

        let req = demo_snapshot(0).pending.remove(0);
        m.apply(&Message::RequestAdded { request: req });
        assert_eq!(m.pending_count(), 1);
        assert_eq!(m.glyph(), Glyph::Attention);
    }

    #[test]
    fn ended_sessions_in_a_snapshot_are_not_live() {
        let mut snap = demo_snapshot(0);
        snap.pending.clear();
        snap.sessions
            .iter_mut()
            .for_each(|s: &mut SessionView| s.state = SessionState::Ended);
        assert_eq!(TrayModel::from_snapshot(&snap).glyph(), Glyph::Sleeping);
    }

    #[test]
    fn dim_glyph_halves_alpha() {
        let full = image(Glyph::Sleeping);
        let dim = image(Glyph::SleepingDim);
        assert_eq!((full.width(), full.height()), (44, 44));
        let max = |img: &Image| {
            img.rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3])
                .max()
                .unwrap()
        };
        assert_eq!(max(&dim), max(&full) / 2);
    }
}
