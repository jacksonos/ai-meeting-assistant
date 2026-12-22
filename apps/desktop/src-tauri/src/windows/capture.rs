//! Exclusion of the overlay from screen capture (ADR-009).
//!
//! `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` needs Windows 10 2004+.
//! It only affects capture methods that honour display affinity: it is NOT a
//! guarantee of invisibility. Results per app are tracked in
//! `docs/06-quality/capture-exclusion-tests.md`. Other systems have no
//! equivalent (ADR-022): the UI must say that the overlay is visible.

use serde::Serialize;
use tauri::{Runtime, WebviewWindow};

/// Capture exclusion as last applied, reported to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStatus {
    /// Whether this system can exclude a window from capture at all.
    pub supported: bool,
    /// What the user asked for.
    pub requested: bool,
    /// Whether the OS accepted the request.
    pub active: bool,
    pub error: Option<String>,
}

impl CaptureStatus {
    pub fn from_result(requested: bool, result: Result<(), String>) -> Self {
        match result {
            Ok(()) => CaptureStatus {
                supported: SUPPORTED,
                requested,
                active: requested,
                error: None,
            },
            Err(error) => CaptureStatus {
                supported: SUPPORTED,
                requested,
                active: false,
                error: Some(error),
            },
        }
    }
}

pub const SUPPORTED: bool = cfg!(windows);

/// Turns capture exclusion on or off for `window`.
pub fn set_excluded<R: Runtime>(window: &WebviewWindow<R>, excluded: bool) -> Result<(), String> {
    platform::set_excluded(window, excluded)
}

#[cfg(windows)]
mod platform {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use tauri::{Runtime, WebviewWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };

    pub fn set_excluded<R: Runtime>(
        window: &WebviewWindow<R>,
        excluded: bool,
    ) -> Result<(), String> {
        let handle = window.window_handle().map_err(|e| e.to_string())?;
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return Err("not a Win32 window".into());
        };
        let affinity = if excluded {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        // SAFETY: `hwnd` comes from a live window owned by this process and
        // the call only changes a display attribute of that window.
        let ok = unsafe { SetWindowDisplayAffinity(win32.hwnd.get() as _, affinity) };
        if ok == 0 {
            Err(format!(
                "SetWindowDisplayAffinity failed: {}",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use tauri::{Runtime, WebviewWindow};

    pub fn set_excluded<R: Runtime>(
        _window: &WebviewWindow<R>,
        excluded: bool,
    ) -> Result<(), String> {
        if excluded {
            Err("Este sistema no permite ocultar el overlay al compartir pantalla".into())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_only_when_requested_and_accepted() {
        assert!(CaptureStatus::from_result(true, Ok(())).active);
        assert!(!CaptureStatus::from_result(false, Ok(())).active);
        let failed = CaptureStatus::from_result(true, Err("boom".into()));
        assert!(!failed.active);
        assert_eq!(failed.error.as_deref(), Some("boom"));
    }
}
