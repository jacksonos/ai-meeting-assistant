//! Overlay window management: visual modes, placement and capture exclusion (ADR-009).
//!
//! See `docs/01-architecture/desktop/overlay-windows.md`.

pub mod capture;
#[cfg(target_os = "linux")]
pub mod gnome_capture;
#[cfg(target_os = "linux")]
pub mod gtk_overlay;
pub mod layout;

use serde::{Deserialize, Serialize};
#[cfg(not(target_os = "linux"))]
use tauri::{LogicalSize, PhysicalPosition, Runtime, WebviewWindow};

/// Visual state of the overlay (docs §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayMode {
    Compact,
    Expanded,
    Hidden,
}

impl OverlayMode {
    /// Logical (DPI-independent) size for visible modes.
    pub fn logical_size(self) -> Option<(f64, f64)> {
        match self {
            OverlayMode::Compact => Some((360.0, 96.0)),
            OverlayMode::Expanded => Some((420.0, 520.0)),
            OverlayMode::Hidden => None,
        }
    }
}

/// Applies `mode` to the window. Resizing keeps the top-right corner fixed,
/// so expanding never pushes the overlay off the right edge of the screen.
#[cfg(not(target_os = "linux"))]
pub fn apply_mode<R: Runtime>(window: &WebviewWindow<R>, mode: OverlayMode) -> tauri::Result<()> {
    let Some((width, height)) = mode.logical_size() else {
        return window.hide();
    };

    let scale = window.scale_factor()?;
    let old_pos = window.outer_position()?;
    let old_size = window.outer_size()?;
    let new_width = (width * scale).round() as i32;

    window.set_size(LogicalSize::new(width, height))?;
    let x = layout::keep_right_edge(old_pos.x, old_size.width as i32, new_width);
    window.set_position(PhysicalPosition::new(x, old_pos.y))?;

    window.show()
}

/// Places the window at the top-right corner of the work area of its monitor.
#[cfg(not(target_os = "linux"))]
pub fn place_top_right<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<()> {
    let Some(monitor) = window.current_monitor()?.or(window.primary_monitor()?) else {
        return Ok(());
    };
    let area = monitor.work_area();
    let size = window.outer_size()?;
    let margin = (layout::SCREEN_MARGIN * monitor.scale_factor()).round() as i32;
    let (x, y) = layout::top_right(
        (area.position.x, area.position.y),
        (area.size.width as i32, area.size.height as i32),
        (size.width as i32, size.height as i32),
        margin,
    );
    window.set_position(PhysicalPosition::new(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_visible_modes_have_a_size() {
        assert!(OverlayMode::Compact.logical_size().is_some());
        assert!(OverlayMode::Expanded.logical_size().is_some());
        assert_eq!(OverlayMode::Hidden.logical_size(), None);
    }

    #[test]
    fn expanded_is_larger_than_compact() {
        let (cw, ch) = OverlayMode::Compact.logical_size().unwrap();
        let (ew, eh) = OverlayMode::Expanded.logical_size().unwrap();
        assert!(ew >= cw && eh > ch);
    }

    #[test]
    fn mode_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&OverlayMode::Expanded).unwrap(),
            "\"expanded\""
        );
        assert_eq!(
            serde_json::from_str::<OverlayMode>("\"hidden\"").unwrap(),
            OverlayMode::Hidden
        );
    }
}
