//! Global hotkeys (ADR-014): `Ctrl+Alt+…`, chosen not to clash with Teams/Slack.
//!
//! `Esc` (close the expanded view) is handled by the UI and only works while
//! the overlay has focus. `Ctrl+Alt+G` (Agent mode) is reserved but not
//! registered: Agent Path is post-v1 (ADR-011).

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
