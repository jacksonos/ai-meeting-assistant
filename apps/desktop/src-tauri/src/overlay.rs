//! Overlay controller: single owner of the overlay mode and capture-exclusion
//! state. Commands and hotkeys go through it, and every change is pushed to
//! the UI with the `overlay://status` event.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

use crate::hotkeys::{HotkeyFailure, HotkeySetup, HotkeySupport};
use crate::windows::{self, OverlayMode, capture::CaptureStatus};

pub const MAIN_WINDOW: &str = "main";
pub const STATUS_EVENT: &str = "overlay://status";

/// Snapshot sent to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayStatus {
    pub mode: OverlayMode,
    pub capture: CaptureStatus,
    pub hotkey_failures: Vec<HotkeyFailure>,
    pub hotkey_support: HotkeySupport,
}

struct Inner {
    mode: OverlayMode,
    /// Mode to restore when the overlay is shown again.
    last_visible: OverlayMode,
    capture: CaptureStatus,
    hotkeys: HotkeySetup,
}

pub struct OverlayController {
    inner: Mutex<Inner>,
    /// Held while capture exclusion is applied and stored, so that the status
    /// always describes the last call. Never taken while `inner` is held.
    capture_change: Mutex<()>,
    #[cfg(target_os = "linux")]
    anchor: windows::gtk_overlay::Anchor,
}

impl Default for OverlayController {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                mode: OverlayMode::Hidden,
                last_visible: OverlayMode::Compact,
                capture: CaptureStatus {
                    supported: windows::capture::SUPPORTED,
                    setup: windows::capture::SETUP,
                    requested: true,
                    active: false,
                    error: None,
                },
                hotkeys: HotkeySetup::default(),
            }),
            capture_change: Mutex::new(()),
            #[cfg(target_os = "linux")]
            anchor: windows::gtk_overlay::Anchor::default(),
        }
    }
}

/// Mode reached by the show/hide hotkey.
pub fn toggled(mode: OverlayMode, last_visible: OverlayMode) -> OverlayMode {
    match mode {
        OverlayMode::Hidden => last_visible,
        OverlayMode::Compact | OverlayMode::Expanded => OverlayMode::Hidden,
    }
}

fn main_window<R: Runtime>(app: &AppHandle<R>) -> Result<WebviewWindow<R>, String> {
    app.get_webview_window(MAIN_WINDOW)
        .ok_or_else(|| "main window not found".to_string())
}

impl OverlayController {
    pub fn status(&self) -> OverlayStatus {
        let inner = self.inner.lock().expect("overlay state poisoned");
        OverlayStatus {
            mode: inner.mode,
            capture: inner.capture.clone(),
            hotkey_failures: inner.hotkeys.failures.clone(),
            hotkey_support: inner.hotkeys.support,
        }
    }

    /// First display. Capture exclusion is applied while the window is still
    /// hidden, so the overlay is never shown unprotected.
    pub fn init<R: Runtime>(&self, app: &AppHandle<R>) -> Result<(), String> {
        let window = main_window(app)?;
        let requested = self
            .inner
            .lock()
            .expect("overlay state poisoned")
            .capture
            .requested;
        #[cfg(target_os = "linux")]
        windows::gnome_capture::init(app);
        let capture = windows::capture::apply(&window, requested);
        if let Some(error) = &capture.error {
            eprintln!("capture exclusion not applied: {error}");
        }
        self.inner.lock().expect("overlay state poisoned").capture = capture;
        #[cfg(not(target_os = "linux"))]
        windows::place_top_right(&window).map_err(|e| e.to_string())?;
        self.set_mode(app, OverlayMode::Compact)
    }

    pub fn set_hotkeys<R: Runtime>(&self, app: &AppHandle<R>, setup: HotkeySetup) {
        self.inner.lock().expect("overlay state poisoned").hotkeys = setup;
        self.emit(app);
    }

    pub fn set_mode<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        mode: OverlayMode,
    ) -> Result<(), String> {
        let window = main_window(app)?;
        #[cfg(not(target_os = "linux"))]
        windows::apply_mode(&window, mode).map_err(|e| e.to_string())?;
        #[cfg(target_os = "linux")]
        windows::gtk_overlay::apply_mode(&window, mode, &self.anchor).map_err(|e| e.to_string())?;
        {
            let mut inner = self.inner.lock().expect("overlay state poisoned");
            inner.mode = mode;
            if mode != OverlayMode::Hidden {
                inner.last_visible = mode;
            }
        }
        self.emit(app);
        Ok(())
    }

    pub fn toggle_visibility<R: Runtime>(&self, app: &AppHandle<R>) -> Result<(), String> {
        let target = {
            let inner = self.inner.lock().expect("overlay state poisoned");
            toggled(inner.mode, inner.last_visible)
        };
        self.set_mode(app, target)
    }

    /// Shows the overlay if hidden; leaves a visible overlay as it is.
    pub fn ensure_visible<R: Runtime>(&self, app: &AppHandle<R>) -> Result<(), String> {
        let (mode, last_visible) = {
            let inner = self.inner.lock().expect("overlay state poisoned");
            (inner.mode, inner.last_visible)
        };
        if mode == OverlayMode::Hidden {
            self.set_mode(app, last_visible)
        } else {
            Ok(())
        }
    }

    pub fn set_capture_exclusion<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        excluded: bool,
    ) -> Result<(), String> {
        self.change_capture(app, Some(excluded))
    }

    /// `None` applies the user's current choice again.
    fn change_capture<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        excluded: Option<bool>,
    ) -> Result<(), String> {
        let window = main_window(app)?;
        {
            let _change = self.capture_change.lock().expect("overlay state poisoned");
            let excluded = excluded.unwrap_or_else(|| self.status().capture.requested);
            let capture = windows::capture::apply(&window, excluded);
            self.inner.lock().expect("overlay state poisoned").capture = capture;
        }
        self.emit(app);
        Ok(())
    }

    /// Applies the user's choice again after the system support changed.
    #[cfg(target_os = "linux")]
    pub fn refresh_capture<R: Runtime>(&self, app: &AppHandle<R>) {
        if let Err(e) = self.change_capture(app, None) {
            eprintln!("capture exclusion not refreshed: {e}");
        }
    }

    fn emit<R: Runtime>(&self, app: &AppHandle<R>) {
        if let Err(e) = app.emit_to(MAIN_WINDOW, STATUS_EVENT, self.status()) {
            eprintln!("failed to emit overlay status: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_hides_any_visible_mode() {
        assert_eq!(
            toggled(OverlayMode::Compact, OverlayMode::Compact),
            OverlayMode::Hidden
        );
        assert_eq!(
            toggled(OverlayMode::Expanded, OverlayMode::Expanded),
            OverlayMode::Hidden
        );
    }

    #[test]
    fn toggling_restores_the_last_visible_mode() {
        assert_eq!(
            toggled(OverlayMode::Hidden, OverlayMode::Expanded),
            OverlayMode::Expanded
        );
        assert_eq!(
            toggled(OverlayMode::Hidden, OverlayMode::Compact),
            OverlayMode::Compact
        );
    }

    #[test]
    fn starts_hidden_with_capture_exclusion_requested() {
        let status = OverlayController::default().status();
        assert_eq!(status.mode, OverlayMode::Hidden);
        assert!(status.capture.requested);
        assert!(!status.capture.active);
    }
}
