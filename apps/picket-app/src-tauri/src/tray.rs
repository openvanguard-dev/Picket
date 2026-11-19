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
use tauri::{AppHandle, LogicalPosition, Manager, PhysicalPosition, Rect, Runtime};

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
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                position,
                rect,
                ..
            } = event
            {
                toggle_popover(tray.app_handle(), position, rect);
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

/// Debug trace on stderr when `PICKET_APP_DEBUG` is set.
pub fn trace(what: &str) {
    if std::env::var_os("PICKET_APP_DEBUG").is_some() {
        eprintln!("[picket-app] {what}");
    }
}

/// Opens the popover under the tray icon without a click (double-click on Pip, menus).
pub fn show_popover<R: Runtime>(app: &AppHandle<R>) {
    if popover_visible(app) {
        if let Some(win) = app.get_webview_window(WINDOW_LABEL) {
            let _ = win.set_focus();
        }
        return;
    }
    let Some(icon) = app
        .tray_by_id(TRAY_ID)
        .and_then(|t| t.rect().ok().flatten())
    else {
        return;
    };
    let pos = icon.position.to_physical::<f64>(1.0);
    let size = icon.size.to_physical::<f64>(1.0);
    let click = PhysicalPosition::new(pos.x + size.width / 2.0, pos.y + size.height / 2.0);
    // Not a fresh tray click: skip the just-hidden guard.
    if let Some(state) = app.try_state::<PopoverState>() {
        *state.hidden_at.lock().expect("popover state poisoned") = None;
    }
    toggle_popover(app, click, icon);
}

fn toggle_popover<R: Runtime>(app: &AppHandle<R>, click: PhysicalPosition<f64>, icon: Rect) {
    let Some(win) = app.get_webview_window(WINDOW_LABEL) else {
        trace("tray click: no popover window");
        return;
    };
    trace(&format!(
        "tray click: visible={:?}",
        win.is_visible().unwrap_or(false)
    ));
    if win.is_visible().unwrap_or(false) {
        hide_popover(app);
        return;
    }
    let just_hidden = app
        .try_state::<PopoverState>()
        .and_then(|s| *s.hidden_at.lock().expect("popover state poisoned"))
        .is_some_and(|t| t.elapsed() < REOPEN_GUARD);
    if just_hidden {
        trace("tray click ignored: popover was hidden a moment ago");
        return;
    }
    // Centred under the tray icon, on the display that was clicked.
    let displays: Vec<Display> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| Display {
            x: f64::from(m.position().x),
            y: f64::from(m.position().y),
            w: f64::from(m.size().width),
            h: f64::from(m.size().height),
            scale: m.scale_factor(),
        })
        .collect();
    let icon_bottom =
        icon.position.to_physical::<f64>(1.0).y + icon.size.to_physical::<f64>(1.0).height;
    let size = win
        .outer_size()
        .ok()
        .zip(win.scale_factor().ok())
        .map(|(s, f)| (f64::from(s.width) / f, f64::from(s.height) / f))
        .unwrap_or((380.0, 560.0));
    if let Some((x, y)) = popover_origin((click.x, click.y), icon_bottom, &displays, size) {
        trace(&format!("popover at {x:.0},{y:.0} pt"));
        let _ = win.set_position(LogicalPosition::new(x, y));
    }
    let shown = win.show();
    let focused = win.set_focus();
    trace(&format!("popover show={shown:?} focus={focused:?}"));
}

/// A display as `tao` reports it on macOS: origin and size in physical pixels, i.e.
/// points × that display's own scale factor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
}

/// Gap between the menu bar and the popover, and from the screen edges, in points.
const POPOVER_GAP: f64 = 6.0;

/// Top-left corner for the popover, in points (macOS's global coordinate space).
///
/// The tray reports the click and the icon in physical pixels of the display holding the
/// icon (points × that display's scale), so each display is tested in its own scale. This
/// keeps the popover on the clicked display when displays have different scales, which a
/// single window-wide scale factor gets wrong.
pub fn popover_origin(
    click: (f64, f64),
    icon_bottom: f64,
    displays: &[Display],
    size: (f64, f64),
) -> Option<(f64, f64)> {
    displays.iter().find_map(|d| {
        let (cx, cy) = (click.0 / d.scale, click.1 / d.scale);
        let (left, top) = (d.x / d.scale, d.y / d.scale);
        let (right, bottom) = (left + d.w / d.scale, top + d.h / d.scale);
        if cx < left || cx >= right || cy < top || cy >= bottom {
            return None;
        }
        let x = (cx - size.0 / 2.0).clamp(left + POPOVER_GAP, right - size.0 - POPOVER_GAP);
        let y = icon_bottom / d.scale + POPOVER_GAP;
        Some((x, y.min(bottom - size.1).max(top)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Built-in Retina display (1470×956 pt at 2×) with a 1080p display (1×) to its right.
    const BUILT_IN: Display = Display {
        x: 0.0,
        y: 0.0,
        w: 2940.0,
        h: 1912.0,
        scale: 2.0,
    };
    const EXTERNAL: Display = Display {
        x: 1470.0,
        y: 0.0,
        w: 1920.0,
        h: 1080.0,
        scale: 1.0,
    };

    #[test]
    fn popover_opens_under_the_icon_on_the_clicked_display() {
        let displays = [BUILT_IN, EXTERNAL];
        // Icon at x=3000 pt on the external display: physical = points × 1.
        let (x, y) = popover_origin((3000.0, 12.0), 24.0, &displays, (380.0, 560.0)).unwrap();
        assert!(
            (1470.0..3390.0).contains(&x),
            "x={x} must be on the external display"
        );
        assert_eq!((x, y), (2810.0, 30.0));
        // Icon at x=1200 pt on the built-in display: physical = points × 2.
        let (x, y) = popover_origin((2400.0, 24.0), 74.0, &displays, (380.0, 560.0)).unwrap();
        assert_eq!((x, y), (1010.0, 43.0));
        // Near a display edge it is kept on that display.
        let (x, _) = popover_origin((3380.0, 12.0), 24.0, &displays, (380.0, 560.0)).unwrap();
        assert_eq!(x, 3390.0 - 380.0 - POPOVER_GAP);
        assert_eq!(
            popover_origin((9999.0, 9999.0), 0.0, &displays, (380.0, 560.0)),
            None
        );
    }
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
