//! Companion mode: Pip on the desktop in a small transparent window.
//!
//! The window is sized to its content (Pip, plus the speech bubble while one shows),
//! because the whole window rectangle catches clicks. It stays anchored to a corner of
//! a display's work area; after the user drags it, it snaps to the nearest corner.
//! All placement maths is in points (macOS global coordinates), see `tray.rs`.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Runtime, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::settings::{Corner, Settings};

pub const LABEL: &str = "companion";
/// Gap between Pip's window and the screen edges, in points.
const MARGIN: f64 = 16.0;
/// Our own moves fire `Moved` too; ignore those for this long.
const SELF_MOVE_GUARD: Duration = Duration::from_millis(400);
/// Wait this long after the last drag movement before snapping.
const SNAP_DELAY: Duration = Duration::from_millis(250);

/// A display's work area (menu bar and Dock excluded), in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    fn contains(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Top-left corner for a window of `size` anchored to `corner` of `area`, in points.
pub fn anchored_origin(area: Area, size: (f64, f64), corner: Corner) -> (f64, f64) {
    let left = area.x + MARGIN;
    let right = area.x + area.w - size.0 - MARGIN;
    let top = area.y + MARGIN;
    let bottom = area.y + area.h - size.1 - MARGIN;
    match corner {
        Corner::TopLeft => (left, top),
        Corner::TopRight => (right, top),
        Corner::BottomLeft => (left, bottom),
        Corner::BottomRight => (right, bottom),
    }
}

/// The corner of `area` nearest to `point`.
pub fn nearest_corner(area: Area, point: (f64, f64)) -> Corner {
    let left = point.0 < area.x + area.w / 2.0;
    let top = point.1 < area.y + area.h / 2.0;
    match (top, left) {
        (true, true) => Corner::TopLeft,
        (true, false) => Corner::TopRight,
        (false, true) => Corner::BottomLeft,
        (false, false) => Corner::BottomRight,
    }
}

/// The area holding `point`, else the first one (the primary display comes first).
pub fn area_for(areas: &[Area], point: (f64, f64)) -> Option<Area> {
    areas
        .iter()
        .copied()
        .find(|a| a.contains(point))
        .or(areas.first().copied())
}

/// Every display's work area in points. `tao` reports physical pixels as points ×
/// that display's own scale, so each is divided by its own scale.
fn work_areas<R: Runtime>(app: &AppHandle<R>) -> Vec<Area> {
    let primary = app.primary_monitor().ok().flatten();
    let mut monitors = app.available_monitors().unwrap_or_default();
    // Primary first, so it is the fallback.
    if let Some(p) = &primary {
        monitors.sort_by_key(|m| m.name() != p.name());
    }
    monitors
        .iter()
        .map(|m| {
            let wa = m.work_area();
            let s = m.scale_factor();
            Area {
                x: f64::from(wa.position.x) / s,
                y: f64::from(wa.position.y) / s,
                w: f64::from(wa.size.width) / s,
                h: f64::from(wa.size.height) / s,
            }
        })
        .collect()
}

/// Runtime state of the companion window.
#[derive(Default)]
pub struct CompanionState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// The display Pip lives on (points).
    area: Option<Area>,
    /// Content size in points, as last reported by the webview.
    size: Option<(f64, f64)>,
    moved_by_us_at: Option<Instant>,
    last_user_move: Option<Instant>,
    /// Set while the user chose "Hide for 1 hour".
    hidden_until: Option<Instant>,
}

impl CompanionState {
    /// Whether Pip is on screen now (Companion style and not snoozed).
    pub fn visible<R: Runtime>(&self, app: &AppHandle<R>) -> bool {
        let snoozed = self
            .inner
            .lock()
            .expect("companion state poisoned")
            .hidden_until
            .is_some_and(|t| Instant::now() < t);
        !snoozed && app.get_webview_window(LABEL).is_some()
    }
}

fn window<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
    app.get_webview_window(LABEL)
}

/// Creates or removes the companion window to match `settings`, and applies its options.
pub fn sync<R: Runtime>(app: &AppHandle<R>, settings: &Settings) -> tauri::Result<()> {
    let companion = settings.style == crate::settings::Style::Companion;
    match (companion, window(app)) {
        (false, Some(win)) => win.destroy()?,
        (false, None) => {}
        (true, Some(win)) => {
            win.set_content_protected(settings.hide_from_capture)?;
            place(app, settings.corner);
        }
        (true, None) => {
            let pip = settings.size.points();
            let size = (pip + 16.0, pip + 16.0);
            let state = app.state::<CompanionState>();
            {
                let mut s = state.inner.lock().expect("companion state poisoned");
                s.size.get_or_insert(size);
            }
            let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
                .title("Pip")
                .inner_size(size.0, size.1)
                .transparent(true)
                .decorations(false)
                .shadow(false)
                .resizable(false)
                .always_on_top(true)
                .visible_on_all_workspaces(true)
                .skip_taskbar(true)
                // Clicks work without first activating Picket, and never pull focus
                // away from the terminal.
                .accept_first_mouse(true)
                .focusable(false)
                .focused(false)
                .content_protected(settings.hide_from_capture)
                .visible(false)
                .build()?;
            place(app, settings.corner);
            win.show()?;
            let handle = app.clone();
            win.on_window_event(move |event| {
                if let tauri::WindowEvent::Moved(_) = event {
                    on_moved(&handle);
                }
            });
        }
    }
    Ok(())
}

/// Puts the window at `corner` of its display, at its current content size.
fn place<R: Runtime>(app: &AppHandle<R>, corner: Corner) {
    let Some(win) = window(app) else { return };
    let state = app.state::<CompanionState>();
    let mut s = state.inner.lock().expect("companion state poisoned");
    let areas = work_areas(app);
    let area = match s.area {
        Some(a) if areas.contains(&a) => a,
        _ => match areas.first() {
            Some(a) => *a,
            None => return,
        },
    };
    s.area = Some(area);
    let size = s.size.unwrap_or((144.0, 144.0));
    let (x, y) = anchored_origin(area, size, corner);
    s.moved_by_us_at = Some(Instant::now());
    let _ = win.set_size(LogicalSize::new(size.0, size.1));
    let _ = win.set_position(LogicalPosition::new(x, y));
}

/// The webview reports its content size (Pip alone, or Pip with a bubble).
pub fn resize<R: Runtime>(app: &AppHandle<R>, width: f64, height: f64, corner: Corner) {
    {
        let state = app.state::<CompanionState>();
        let mut s = state.inner.lock().expect("companion state poisoned");
        s.size = Some((width.clamp(64.0, 640.0), height.clamp(64.0, 800.0)));
    }
    place(app, corner);
}

fn on_moved<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<CompanionState>();
    {
        let mut s = state.inner.lock().expect("companion state poisoned");
        if s.moved_by_us_at
            .is_some_and(|t| t.elapsed() < SELF_MOVE_GUARD)
        {
            return;
        }
        s.last_user_move = Some(Instant::now());
    }
    // Snap once the drag has settled.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SNAP_DELAY).await;
        let state = app.state::<CompanionState>();
        let settled = state
            .inner
            .lock()
            .expect("companion state poisoned")
            .last_user_move
            .is_some_and(|t| t.elapsed() >= SNAP_DELAY);
        if settled {
            snap(&app);
        }
    });
}

/// Moves Pip to the corner nearest to where the user dropped him, on that display.
fn snap<R: Runtime>(app: &AppHandle<R>) {
    let Some(win) = window(app) else { return };
    let (Ok(pos), Ok(size), Ok(scale)) =
        (win.outer_position(), win.outer_size(), win.scale_factor())
    else {
        return;
    };
    let center = (
        (f64::from(pos.x) + f64::from(size.width) / 2.0) / scale,
        (f64::from(pos.y) + f64::from(size.height) / 2.0) / scale,
    );
    let Some(area) = area_for(&work_areas(app), center) else {
        return;
    };
    let corner = nearest_corner(area, center);
    app.state::<CompanionState>()
        .inner
        .lock()
        .expect("companion state poisoned")
        .area = Some(area);
    crate::update_settings(app, |s| s.corner = corner);
}

/// Hides Pip for `duration`, then brings him back if Companion is still on.
pub fn snooze<R: Runtime>(app: &AppHandle<R>, duration: Duration) {
    let Some(win) = window(app) else { return };
    let _ = win.hide();
    app.state::<CompanionState>()
        .inner
        .lock()
        .expect("companion state poisoned")
        .hidden_until = Some(Instant::now() + duration);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(duration).await;
        let state = app.state::<CompanionState>();
        let due = state
            .inner
            .lock()
            .expect("companion state poisoned")
            .hidden_until
            .is_some_and(|t| Instant::now() >= t);
        if due && let Some(win) = window(&app) {
            state
                .inner
                .lock()
                .expect("companion state poisoned")
                .hidden_until = None;
            let _ = win.show();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // Built-in display (1470×956 pt, 2×) with menu bar excluded, and a 1080p display to
    // its right whose top sits 120 pt higher.
    const BUILT_IN: Area = Area {
        x: 0.0,
        y: 37.0,
        w: 1470.0,
        h: 919.0,
    };
    const EXTERNAL: Area = Area {
        x: 1470.0,
        y: -120.0,
        w: 1920.0,
        h: 1055.0,
    };

    #[test]
    fn anchors_each_corner_inside_the_work_area() {
        let size = (144.0, 144.0);
        assert_eq!(
            anchored_origin(BUILT_IN, size, Corner::TopLeft),
            (16.0, 53.0)
        );
        assert_eq!(
            anchored_origin(BUILT_IN, size, Corner::BottomRight),
            (1310.0, 796.0)
        );
        assert_eq!(
            anchored_origin(EXTERNAL, size, Corner::TopRight),
            (3230.0, -104.0)
        );
        // A taller window (bubble showing) grows upwards from a bottom corner.
        let (_, y_small) = anchored_origin(BUILT_IN, (144.0, 144.0), Corner::BottomLeft);
        let (_, y_tall) = anchored_origin(BUILT_IN, (360.0, 400.0), Corner::BottomLeft);
        assert_eq!(y_small - y_tall, 256.0);
    }

    #[test]
    fn snaps_to_the_nearest_corner_of_the_display_it_was_dropped_on() {
        let areas = [BUILT_IN, EXTERNAL];
        let dropped = (3000.0, 800.0);
        let area = area_for(&areas, dropped).unwrap();
        assert_eq!(area, EXTERNAL);
        assert_eq!(nearest_corner(area, dropped), Corner::BottomRight);
        assert_eq!(nearest_corner(BUILT_IN, (100.0, 100.0)), Corner::TopLeft);
        // Dropped off every display: fall back to the primary.
        assert_eq!(area_for(&areas, (-500.0, -500.0)), Some(BUILT_IN));
    }
}
