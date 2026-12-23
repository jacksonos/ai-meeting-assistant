//! Linux session handling (ADR-022).

/// Whether the user session is Wayland. Independent of the GTK backend in use:
/// under XWayland, key grabs still miss keys typed in native Wayland windows.
pub fn is_wayland_session() -> bool {
    is_wayland(
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
    )
}

fn is_wayland(session_type: Option<&str>, wayland_display: Option<&str>) -> bool {
    match session_type {
        Some("wayland") => true,
        Some("x11") => false,
        _ => wayland_display.is_some_and(|d| !d.is_empty()),
    }
}

/// Runs the overlay through XWayland: Wayland lets no app place its window or
/// keep it above the others. An explicit `GDK_BACKEND` is respected.
///
/// Must be called at the start of the process, before any other thread exists.
pub fn use_xwayland() {
    let has_x = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty());
    if has_x && std::env::var_os("GDK_BACKEND").is_none() {
        // SAFETY: called first thing in `run()`, while the process is single-threaded.
        unsafe { std::env::set_var("GDK_BACKEND", "x11") };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_type_wins_over_the_display_variable() {
        assert!(is_wayland(Some("wayland"), None));
        assert!(!is_wayland(Some("x11"), Some("wayland-0")));
        assert!(is_wayland(Some("tty"), Some("wayland-0")));
        assert!(!is_wayland(None, Some("")));
        assert!(!is_wayland(None, None));
    }
}
