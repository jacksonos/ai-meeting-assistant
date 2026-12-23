//! Capture exclusion on GNOME, done by our GNOME Shell extension (ADR-023).
//!
//! The app asks the extension over D-Bus to leave this process's windows out
//! of screen shares. The request ends with the D-Bus connection.

use std::fs;
use std::path::{Path, PathBuf};

use gtk::gio;
use gtk::gio::prelude::*;
use gtk::glib::Variant;
use tauri::{AppHandle, Manager, Runtime};

use super::capture::{CaptureSetup, CaptureStatus};
use crate::hotkeys::gnome::{GSettings, Settings, is_gnome, parse_strings, quote};
use crate::overlay::OverlayController;

const UUID: &str = "capture-exclusion@ai-meeting-copilot";
const FILES: [(&str, &str); 2] = [
    (
        "metadata.json",
        include_str!("../../gnome-extension/metadata.json"),
    ),
    (
        "extension.js",
        include_str!("../../gnome-extension/extension.js"),
    ),
];
/// GNOME Shell versions the extension was tested on; same as in metadata.json.
const SHELL_VERSIONS: [&str; 1] = ["50"];

const SHELL_BUS: &str = "org.gnome.Shell";
const PATH: &str = "/io/github/AiMeetingCopilot/CaptureExclusion";
const IFACE: &str = "io.github.AiMeetingCopilot.CaptureExclusion1";
const TIMEOUT_MS: i32 = 2000;

const SHELL_SCHEMA: &str = "org.gnome.shell";
const ENABLED: &str = "enabled-extensions";
const DISABLED: &str = "disabled-extensions";

enum CallError {
    /// The extension is not running.
    Absent,
    Failed(String),
}

fn call(method: &str) -> Result<(), CallError> {
    let failed = |e: gtk::glib::Error| CallError::Failed(e.message().to_string());
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).map_err(failed)?;
    bus.call_sync(
        Some(SHELL_BUS),
        PATH,
        IFACE,
        method,
        None,
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        TIMEOUT_MS,
        gio::Cancellable::NONE,
    )
    .map(drop)
    .map_err(|e| match e.kind::<gio::DBusError>() {
        Some(
            gio::DBusError::UnknownMethod
            | gio::DBusError::UnknownObject
            | gio::DBusError::UnknownInterface
            | gio::DBusError::ServiceUnknown
            | gio::DBusError::NameHasNoOwner,
        ) => CallError::Absent,
        _ => failed(e),
    })
}

pub fn apply(requested: bool) -> CaptureStatus {
    let result = match call(if requested { "Exclude" } else { "Release" }) {
        Err(CallError::Absent) => {
            return CaptureStatus {
                supported: false,
                setup: missing_setup(),
                requested,
                active: false,
                error: None,
            };
        }
        Ok(()) => Ok(()),
        Err(CallError::Failed(e)) => Err(e),
    };
    CaptureStatus {
        supported: true,
        setup: CaptureSetup::Installed,
        ..CaptureStatus::from_result(requested, result)
    }
}

/// What the user can do about an extension that is not running.
fn missing_setup() -> CaptureSetup {
    let installed = extension_dir().is_some_and(|d| d.join("extension.js").exists());
    if !desktop_supported() {
        return if installed {
            CaptureSetup::Unsupported
        } else {
            CaptureSetup::Unavailable
        };
    }
    // With all extensions off, a new login changes nothing: offer to install,
    // which explains it.
    if installed && is_enabled(&mut GSettings).unwrap_or(false) && !all_disabled(&mut GSettings) {
        CaptureSetup::LoginRequired
    } else {
        CaptureSetup::Available
    }
}

fn desktop_supported() -> bool {
    is_gnome(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
        && shell_version().is_some_and(|v| is_tested(&v))
}

fn all_disabled(settings: &mut dyn Settings) -> bool {
    settings
        .run(&["get", SHELL_SCHEMA, "disable-user-extensions"])
        .is_ok_and(|v| v == "true")
}

fn shell_version() -> Option<String> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    let reply = bus
        .call_sync(
            Some(SHELL_BUS),
            "/org/gnome/Shell",
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&(SHELL_BUS, "ShellVersion").to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .ok()?;
    reply.child_value(0).get::<Variant>()?.get::<String>()
}

fn is_tested(version: &str) -> bool {
    version
        .split('.')
        .next()
        .is_some_and(|major| SHELL_VERSIONS.contains(&major))
}

fn extension_dir() -> Option<PathBuf> {
    Some(
        gtk::glib::user_data_dir()
            .join("gnome-shell/extensions")
            .join(UUID),
    )
}

fn write_files(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir)
        .and_then(|()| {
            FILES
                .iter()
                .try_for_each(|(name, text)| fs::write(dir.join(name), text))
        })
        .map_err(|e| format!("No se pudo copiar la extensión de GNOME: {e}"))
}

/// Removes only what `write_files` created.
fn remove_files(dir: &Path) -> Result<(), String> {
    for (name, _) in FILES {
        match fs::remove_file(dir.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("No se pudo quitar la extensión de GNOME: {e}"));
            }
            _ => {}
        }
    }
    let _ = fs::remove_dir(dir);
    Ok(())
}

fn uuids(settings: &mut dyn Settings, key: &str) -> Result<Vec<String>, String> {
    Ok(parse_strings(&settings.run(&["get", SHELL_SCHEMA, key])?))
}

fn set_uuids(settings: &mut dyn Settings, key: &str, uuids: &[String]) -> Result<(), String> {
    let quoted: Vec<String> = uuids.iter().map(|u| quote(u)).collect();
    let value = format!("[{}]", quoted.join(", "));
    settings.run(&["set", SHELL_SCHEMA, key, &value]).map(drop)
}

fn is_enabled(settings: &mut dyn Settings) -> Result<bool, String> {
    Ok(uuids(settings, ENABLED)?.iter().any(|u| u == UUID)
        && !uuids(settings, DISABLED)?.iter().any(|u| u == UUID))
}

/// Turns our extension on or off; the user's other extensions are kept.
fn set_enabled(settings: &mut dyn Settings, enabled: bool) -> Result<(), String> {
    let mut disabled = uuids(settings, DISABLED)?;
    if disabled.iter().any(|u| u == UUID) {
        disabled.retain(|u| u != UUID);
        set_uuids(settings, DISABLED, &disabled)?;
    }
    let mut list = uuids(settings, ENABLED)?;
    if list.iter().any(|u| u == UUID) != enabled {
        list.retain(|u| u != UUID);
        if enabled {
            list.push(UUID.to_string());
        }
        set_uuids(settings, ENABLED, &list)?;
    }
    Ok(())
}

/// Installs or removes the extension. Only on user request.
pub fn set_installed(installed: bool) -> Result<(), String> {
    let dir = extension_dir().ok_or("No se encontró la carpeta de datos del usuario")?;
    if !installed {
        set_enabled(&mut GSettings, false)?;
        return remove_files(&dir);
    }
    if !desktop_supported() {
        return Err("Solo está disponible en GNOME 50".into());
    }
    if all_disabled(&mut GSettings) {
        return Err(
            "Las extensiones de GNOME están desactivadas. Actívalas en la app Extensiones".into(),
        );
    }
    write_files(&dir)?;
    set_enabled(&mut GSettings, true)
}

/// Updates an installed extension after an app upgrade and follows it being
/// turned on or off in GNOME. Must run on the main thread.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    if let Some(dir) = extension_dir().filter(|d| d.join("extension.js").exists()) {
        let current = FILES
            .iter()
            .all(|(name, text)| fs::read_to_string(dir.join(name)).is_ok_and(|t| t == *text));
        if !current && let Err(e) = write_files(&dir) {
            eprintln!("{e}");
        }
    }
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let app = app.clone();
    let subscription = bus.subscribe_to_signal(
        Some(SHELL_BUS),
        Some(IFACE),
        None,
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| app.state::<OverlayController>().refresh_capture(&app),
    );
    // Lives as long as the app.
    std::mem::forget(subscription);
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[derive(Default)]
    struct Fake(HashMap<String, String>);

    impl Settings for Fake {
        fn run(&mut self, args: &[&str]) -> Result<String, String> {
            match args {
                ["get", _, key] => Ok(self.0.get(*key).cloned().unwrap_or_else(|| "@as []".into())),
                ["set", _, key, value] => {
                    self.0.insert(key.to_string(), value.to_string());
                    Ok(String::new())
                }
                other => Err(format!("unexpected {other:?}")),
            }
        }
    }

    #[test]
    fn enabling_keeps_the_other_extensions() {
        let mut s = Fake::default();
        s.0.insert(ENABLED.into(), "['dock@ubuntu.com']".into());
        s.0.insert(DISABLED.into(), format!("['x@y', '{UUID}']"));
        assert!(!is_enabled(&mut s).unwrap());

        set_enabled(&mut s, true).unwrap();
        set_enabled(&mut s, true).unwrap();
        assert!(is_enabled(&mut s).unwrap());
        assert_eq!(uuids(&mut s, ENABLED).unwrap(), ["dock@ubuntu.com", UUID]);
        assert_eq!(uuids(&mut s, DISABLED).unwrap(), ["x@y"]);

        set_enabled(&mut s, false).unwrap();
        assert_eq!(uuids(&mut s, ENABLED).unwrap(), ["dock@ubuntu.com"]);
    }

    #[test]
    fn removing_leaves_files_it_did_not_create() {
        let dir = std::env::temp_dir().join(format!("copilot-extension-{}", std::process::id()));
        write_files(&dir).unwrap();
        fs::write(dir.join("notes.txt"), "mine").unwrap();
        remove_files(&dir).unwrap();
        assert!(dir.join("notes.txt").exists() && !dir.join("extension.js").exists());
        fs::remove_file(dir.join("notes.txt")).unwrap();
        remove_files(&dir).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn metadata_matches_the_constants() {
        let metadata: serde_json::Value = serde_json::from_str(FILES[0].1).unwrap();
        assert_eq!(metadata["uuid"], UUID);
        assert_eq!(metadata["shell-version"], serde_json::json!(SHELL_VERSIONS));
        assert!(FILES[1].1.contains(PATH) && FILES[1].1.contains(IFACE));
        assert!(is_tested("50.1") && !is_tested("51.0") && !is_tested("5"));
    }
}
