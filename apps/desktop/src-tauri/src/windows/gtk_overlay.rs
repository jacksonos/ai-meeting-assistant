//! Overlay placement on Linux (ADR-022).
//!
//! Talks to GTK directly: Tauri reports the position and size of the last event
//! it saw, which is stale right after showing or resizing the window. The
//! configuration declares the window resizable on Linux, because GTK gives a
//! fixed-size window the natural height of its web view (200 px).

use std::sync::{Arc, Mutex};

use gtk::prelude::*;
use tauri::{Runtime, WebviewWindow};

use super::{OverlayMode, layout};

/// Top-right corner of the overlay in logical pixels: `(right edge, top)`.
/// Kept while hidden, because the window manager forgets the position.
#[derive(Clone, Default)]
pub struct Anchor(Arc<Mutex<Option<(i32, i32)>>>);

/// Applies `mode`, keeping the top-right corner where the user left it.
pub fn apply_mode<R: Runtime>(
    window: &WebviewWindow<R>,
    mode: OverlayMode,
    anchor: &Anchor,
) -> tauri::Result<()> {
    let target = window.clone();
    let anchor = anchor.clone();
    window.run_on_main_thread(move || match target.gtk_window() {
        Ok(gtk_window) => apply(&gtk_window, mode, &anchor),
        Err(e) => eprintln!("cannot change the overlay mode: {e}"),
    })
}

fn apply(window: &gtk::ApplicationWindow, mode: OverlayMode, anchor: &Anchor) {
    let mut anchor = anchor.0.lock().unwrap_or_else(|e| e.into_inner());
    if window.is_visible()
        && let Some(gdk_window) = window.window()
    {
        let frame = gdk_window.frame_extents();
        *anchor = Some((frame.x() + frame.width(), frame.y()));
    }
    let Some((width, height)) = mode.logical_size() else {
        window.hide();
        return;
    };
    let (width, height) = (width as i32, height as i32);
    // The monitor it was on may have been unplugged while hidden.
    if anchor.is_some_and(|(right, top)| !on_screen(right - width / 2, top)) {
        *anchor = None;
    }
    let (right, top) = *anchor.get_or_insert_with(default_anchor);

    let left = right - width;

    if window.is_visible()
        && let Some(gdk_window) = window.window()
    {
        // One request: moved on its own first, a window that is about to shrink
        // would be stopped at the screen edge by the window manager.
        gdk_window.move_resize(left, top, width, height);
        window.resize(width, height);
        return;
    }
    window.resize(width, height);
    window.move_(left, top);
    window.show_all();
    // The window manager may place a newly shown window by itself.
    window.move_(left, top);
}

/// Whether some connected monitor shows the point.
fn on_screen(x: i32, y: i32) -> bool {
    gtk::gdk::Display::default().is_some_and(|display| {
        (0..display.n_monitors())
            .filter_map(|i| display.monitor(i))
            .map(|m| m.geometry())
            .any(|g| {
                (g.x()..g.x() + g.width()).contains(&x) && (g.y()..g.y() + g.height()).contains(&y)
            })
    })
}

/// Top-right corner of the work area of the primary monitor.
fn default_anchor() -> (i32, i32) {
    let monitor =
        gtk::gdk::Display::default().and_then(|d| d.primary_monitor().or_else(|| d.monitor(0)));
    let Some(area) = monitor.map(|m| m.workarea()) else {
        return (0, 0);
    };
    // A zero-width window at that corner sits exactly on its right edge.
    layout::top_right(
        (area.x(), area.y()),
        (area.width(), area.height()),
        (0, 0),
        layout::SCREEN_MARGIN as i32,
    )
}
