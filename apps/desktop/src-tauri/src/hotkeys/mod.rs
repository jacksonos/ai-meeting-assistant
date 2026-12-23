//! Global hotkeys (ADR-014): `Ctrl+Alt+…`, chosen not to clash with Teams/Slack.
//!
//! `Esc` (close the expanded view) is handled by the UI and only works while
//! the overlay has focus. `Ctrl+Alt+G` (Agent mode) is reserved but not
//! registered: Agent Path is post-v1 (ADR-011).
//!
//! On Wayland an app cannot grab keys globally. There the desktop owns the
//! shortcuts and runs this binary again with `--action=<name>`, which the
//! single-instance plugin forwards to the running app (ADR-022).

#[cfg(target_os = "linux")]
pub(crate) mod gnome;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::audio::AudioController;
use crate::overlay::{MAIN_WINDOW, OverlayController};

pub const HOTKEY_EVENT: &str = "overlay://hotkey";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HotkeyAction {
    ToggleVisibility,
    TogglePause,
    RequestSuggestion,
}

impl HotkeyAction {
    /// Value of `--action=`, used by desktop shortcuts.
    #[cfg(target_os = "linux")]
    pub fn cli_name(self) -> &'static str {
        match self {
            HotkeyAction::ToggleVisibility => "toggle-visibility",
            HotkeyAction::TogglePause => "toggle-pause",
            HotkeyAction::RequestSuggestion => "request-suggestion",
        }
    }
}

/// How the global hotkeys work in this session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum HotkeySupport {
    /// Registered by the app itself.
    #[default]
    Native,
    /// The desktop can run them, but they are not set up (or are outdated).
    DesktopPending,
    /// Bound in the desktop settings.
    DesktopReady,
    /// The user has to bind them by hand in the desktop settings.
    Manual,
}

#[derive(Debug, Clone, Default)]
pub struct HotkeySetup {
    pub support: HotkeySupport,
    pub failures: Vec<HotkeyFailure>,
}

#[derive(Debug, Clone, Copy)]
pub struct Binding {
    pub accelerator: &'static str,
    pub action: HotkeyAction,
}

/// Defaults from ADR-014. Making them user-configurable needs persistent
/// settings (M7); until then they live here.
pub const DEFAULT_BINDINGS: &[Binding] = &[
    Binding {
        accelerator: "Ctrl+Alt+Space",
        action: HotkeyAction::ToggleVisibility,
    },
    Binding {
        accelerator: "Ctrl+Alt+P",
        action: HotkeyAction::TogglePause,
    },
    Binding {
        accelerator: "Ctrl+Alt+Enter",
        action: HotkeyAction::RequestSuggestion,
    },
];

/// A hotkey that could not be registered, usually because another app owns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyFailure {
    pub accelerator: String,
    pub action: HotkeyAction,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
struct HotkeyPayload {
    action: HotkeyAction,
}

/// Makes the hotkeys work in this session, as far as possible without asking.
pub fn setup<R: Runtime>(app: &AppHandle<R>) -> HotkeySetup {
    #[cfg(target_os = "linux")]
    if crate::linux::is_wayland_session() {
        return gnome::current_setup();
    }
    HotkeySetup {
        support: HotkeySupport::Native,
        failures: register_defaults(app),
    }
}

/// Adds or removes the shortcuts in the desktop settings.
pub fn set_desktop_shortcuts(enabled: bool) -> Result<HotkeySetup, String> {
    #[cfg(target_os = "linux")]
    if crate::linux::is_wayland_session() {
        return gnome::set_enabled(enabled);
    }
    let _ = enabled;
    Err("Esta sesión no necesita atajos del escritorio".into())
}

/// Action requested with `--action=<name>`, if any.
#[cfg(target_os = "linux")]
pub fn action_from_args(args: impl IntoIterator<Item = impl AsRef<str>>) -> Option<HotkeyAction> {
    args.into_iter().find_map(|arg| {
        let name = arg.as_ref().strip_prefix("--action=")?;
        DEFAULT_BINDINGS
            .iter()
            .map(|b| b.action)
            .find(|a| a.cli_name() == name)
    })
}

/// The binary was launched again: run its action, or just show the overlay.
#[cfg(target_os = "linux")]
pub fn handle_second_launch<R: Runtime>(app: &AppHandle<R>, args: &[String]) {
    if let Some(action) = action_from_args(args) {
        dispatch(app, action);
    } else if let Err(e) = app.state::<OverlayController>().ensure_visible(app) {
        eprintln!("cannot show the overlay: {e}");
    }
}

/// Registers every default binding and returns the ones that failed, so the
/// UI can tell the user about conflicts instead of failing silently.
pub fn register_defaults<R: Runtime>(app: &AppHandle<R>) -> Vec<HotkeyFailure> {
    DEFAULT_BINDINGS
        .iter()
        .filter_map(|binding| {
            let action = binding.action;
            app.global_shortcut()
                .on_shortcut(binding.accelerator, move |app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        dispatch(app, action);
                    }
                })
                .err()
                .map(|e| HotkeyFailure {
                    accelerator: binding.accelerator.to_string(),
                    action,
                    reason: e.to_string(),
                })
        })
        .collect()
}

fn dispatch<R: Runtime>(app: &AppHandle<R>, action: HotkeyAction) {
    let controller = app.state::<OverlayController>();
    let result = match action {
        HotkeyAction::ToggleVisibility => controller.toggle_visibility(app),
        // No-op while Idle: capture only starts from an explicit "Escuchar" (ADR-016).
        HotkeyAction::TogglePause => {
            app.state::<AudioController>().toggle_paused();
            Ok(())
        }
        // Suggestions arrive in M4: for now the UI reacts to the event.
        HotkeyAction::RequestSuggestion => controller.ensure_visible(app),
    };
    if let Err(e) = result {
        eprintln!("hotkey {action:?} failed: {e}");
    }
    if action != HotkeyAction::ToggleVisibility
        && let Err(e) = app.emit_to(MAIN_WINDOW, HOTKEY_EVENT, HotkeyPayload { action })
    {
        eprintln!("failed to emit hotkey event: {e}");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use tauri_plugin_global_shortcut::{Modifiers, Shortcut};

    use super::*;

    fn parse(accelerator: &str) -> Shortcut {
        accelerator
            .parse()
            .unwrap_or_else(|e| panic!("{accelerator} does not parse: {e:?}"))
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn every_action_round_trips_through_the_command_line() {
        for b in DEFAULT_BINDINGS {
            let arg = format!("--action={}", b.action.cli_name());
            assert_eq!(action_from_args(["app", &arg]), Some(b.action));
        }
        assert_eq!(action_from_args(["app"]), None);
        assert_eq!(action_from_args(["app", "--action=rm"]), None);
    }

    #[test]
    fn defaults_parse_and_are_unique() {
        let ids: HashSet<u32> = DEFAULT_BINDINGS
            .iter()
            .map(|b| parse(b.accelerator).id())
            .collect();
        assert_eq!(ids.len(), DEFAULT_BINDINGS.len());
    }

    #[test]
    fn defaults_use_ctrl_alt_and_nothing_else() {
        for binding in DEFAULT_BINDINGS {
            assert_eq!(
                parse(binding.accelerator).mods,
                Modifiers::CONTROL | Modifiers::ALT,
                "{}",
                binding.accelerator
            );
        }
    }

    #[test]
    fn defaults_avoid_known_meeting_app_shortcuts() {
        let known = [
            "Ctrl+Shift+M",
            "Ctrl+Shift+A",
            "Ctrl+Enter",
            "Ctrl+Shift+Space",
        ];
        let defaults: HashSet<u32> = DEFAULT_BINDINGS
            .iter()
            .map(|b| parse(b.accelerator).id())
            .collect();
        for accelerator in known {
            assert!(
                !defaults.contains(&parse(accelerator).id()),
                "{accelerator} must not be a default"
            );
        }
    }

    #[test]
    fn every_action_has_exactly_one_binding() {
        for action in [
            HotkeyAction::ToggleVisibility,
            HotkeyAction::TogglePause,
            HotkeyAction::RequestSuggestion,
        ] {
            assert_eq!(
                DEFAULT_BINDINGS
                    .iter()
                    .filter(|b| b.action == action)
                    .count(),
                1,
                "{action:?}"
            );
        }
    }
}
