//! Global shortcuts bound in GNOME's own settings (ADR-022).
//!
//! Uses the `gsettings` tool instead of GIO: inside an AppImage the bundled GIO
//! may not see the user's dconf database. Existing user shortcuts are kept.

use std::process::Command;

use super::{DEFAULT_BINDINGS, HotkeyAction, HotkeyFailure, HotkeySetup, HotkeySupport};

const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const LIST_KEY: &str = "custom-keybindings";
const PATH_PREFIX: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/ai-meeting-copilot-";

/// Access to the settings store; faked in tests.
pub(crate) trait Settings {
    fn run(&mut self, args: &[&str]) -> Result<String, String>;
}

pub(crate) struct GSettings;

impl Settings for GSettings {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        let output = Command::new("gsettings")
            .args(args)
            // AppImage variables that would break a system binary.
            .env_remove("LD_LIBRARY_PATH")
            .env_remove("GIO_MODULE_DIR")
            .env_remove("GIO_EXTRA_MODULES")
            .env_remove("GSETTINGS_SCHEMA_DIR")
            .output()
            .map_err(|e| format!("No se pudo ejecutar gsettings: {e}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            Err(format!(
                "gsettings falló: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    }
}

pub fn current_setup() -> HotkeySetup {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !is_gnome(&desktop) {
        return manual();
    }
    match executable() {
        Ok(exe) => read_setup(&mut GSettings, &exe).unwrap_or_else(|e| {
            eprintln!("cannot read GNOME shortcuts: {e}");
            manual()
        }),
        Err(_) => manual(),
    }
}

pub fn set_enabled(enabled: bool) -> Result<HotkeySetup, String> {
    if !is_gnome(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()) {
        return Err("Solo se pueden configurar automáticamente en GNOME".into());
    }
    let exe = executable()?;
    if enabled {
        install(&mut GSettings, &exe)?;
    } else {
        uninstall(&mut GSettings)?;
    }
    read_setup(&mut GSettings, &exe)
}

fn manual() -> HotkeySetup {
    HotkeySetup {
        support: HotkeySupport::Manual,
        failures: Vec::new(),
    }
}

pub(crate) fn is_gnome(desktop: &str) -> bool {
    desktop.split(':').any(|d| d.eq_ignore_ascii_case("gnome"))
}

/// Path the desktop must run. An AppImage is mounted at a new path every time,
/// so the image itself is used.
fn executable() -> Result<String, String> {
    if let Some(image) = std::env::var("APPIMAGE").ok().filter(|p| !p.is_empty()) {
        return Ok(image);
    }
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .into_os_string()
        .into_string()
        .map_err(|_| "La ruta de la aplicación no es UTF-8".to_string())?;
    // Linux adds this when a package upgrade replaces the running binary.
    Ok(exe.strip_suffix(" (deleted)").unwrap_or(&exe).to_string())
}

fn path_of(action: HotkeyAction) -> String {
    format!("{PATH_PREFIX}{}/", action.cli_name())
}

fn schema_at(path: &str) -> String {
    format!("{MEDIA_KEYS}.custom-keybinding:{path}")
}

/// GNOME splits the command like a shell, so the path is quoted.
fn command_line(exe: &str, action: HotkeyAction) -> String {
    format!(
        "'{}' --action={}",
        exe.replace('\'', r"'\''"),
        action.cli_name()
    )
}

/// `Ctrl+Alt+Enter` -> `<Control><Alt>Return`.
fn gnome_accelerator(accelerator: &str) -> String {
    accelerator
        .split('+')
        .map(|part| match part {
            "Ctrl" => "<Control>".to_string(),
            "Alt" => "<Alt>".to_string(),
            "Enter" => "Return".to_string(),
            key => key.to_lowercase(),
        })
        .collect()
}

/// Canonical form for comparing accelerators written by different tools.
fn normalized(accelerator: &str) -> Vec<String> {
    let mut parts: Vec<String> = accelerator
        .to_lowercase()
        .replace("<primary>", "<control>")
        .replace("<ctrl>", "<control>")
        .replace('<', "")
        .split('>')
        .map(str::to_string)
        .collect();
    parts.sort();
    parts
}

/// GVariant text of a string.
pub(crate) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', r"\\").replace('\'', r"\'"))
}

/// Strings of a GVariant text such as `'a'`, `"it's"`, `['a', 'b']` or `@as []`.
pub(crate) fn parse_strings(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(open) = chars.next() {
        if open != '\'' && open != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = chars.next() {
            match c {
                '\\' => s.extend(chars.next()),
                c if c == open => break,
                c => s.push(c),
            }
        }
        out.push(s);
    }
    out
}

fn list(settings: &mut dyn Settings) -> Result<Vec<String>, String> {
    Ok(parse_strings(
        &settings.run(&["get", MEDIA_KEYS, LIST_KEY])?,
    ))
}

fn set_list(settings: &mut dyn Settings, paths: &[String]) -> Result<(), String> {
    let quoted: Vec<String> = paths.iter().map(|p| quote(p)).collect();
    let value = format!("[{}]", quoted.join(", "));
    settings
        .run(&["set", MEDIA_KEYS, LIST_KEY, &value])
        .map(drop)
}

fn value(settings: &mut dyn Settings, path: &str, key: &str) -> Result<String, String> {
    let text = settings.run(&["get", &schema_at(path), key])?;
    Ok(parse_strings(&text).into_iter().next().unwrap_or_default())
}

fn read_setup(settings: &mut dyn Settings, exe: &str) -> Result<HotkeySetup, String> {
    let paths = list(settings)?;
    let mut ready = true;
    for b in DEFAULT_BINDINGS {
        let path = path_of(b.action);
        // The accelerator is not compared: the user may have changed it in GNOME.
        ready = ready
            && paths.contains(&path)
            && value(settings, &path, "command")? == command_line(exe, b.action);
    }
    Ok(HotkeySetup {
        support: if ready {
            HotkeySupport::DesktopReady
        } else {
            HotkeySupport::DesktopPending
        },
        failures: conflicts(settings, &paths)?,
    })
}

/// Our accelerators already taken by another custom shortcut of the user.
fn conflicts(settings: &mut dyn Settings, paths: &[String]) -> Result<Vec<HotkeyFailure>, String> {
    let mut ours = Vec::new();
    for b in DEFAULT_BINDINGS {
        let path = path_of(b.action);
        // Once installed, the user may have picked another one in GNOME.
        let accelerator = if paths.contains(&path) {
            value(settings, &path, "binding")?
        } else {
            gnome_accelerator(b.accelerator)
        };
        ours.push((b, normalized(&accelerator)));
    }
    let mut failures = Vec::new();
    for path in paths.iter().filter(|p| !p.starts_with(PATH_PREFIX)) {
        let taken = normalized(&value(settings, path, "binding")?);
        for (b, _) in ours.iter().filter(|(_, accelerator)| *accelerator == taken) {
            failures.push(HotkeyFailure {
                accelerator: b.accelerator.to_string(),
                action: b.action,
                reason: format!(
                    "Ya lo usa el atajo de GNOME «{}»",
                    value(settings, path, "name")?
                ),
            });
        }
    }
    Ok(failures)
}

fn install(settings: &mut dyn Settings, exe: &str) -> Result<(), String> {
    let mut paths = list(settings)?;
    for b in DEFAULT_BINDINGS {
        let path = path_of(b.action);
        let schema = schema_at(&path);
        let name = match b.action {
            HotkeyAction::ToggleVisibility => "AI Meeting Copilot: mostrar u ocultar",
            HotkeyAction::TogglePause => "AI Meeting Copilot: pausar o reanudar",
            HotkeyAction::RequestSuggestion => "AI Meeting Copilot: pedir respuesta",
        };
        settings.run(&["set", &schema, "name", &quote(name)])?;
        settings.run(&[
            "set",
            &schema,
            "command",
            &quote(&command_line(exe, b.action)),
        ])?;
        // Keep an accelerator the user changed when only the path is refreshed.
        if !paths.contains(&path) {
            settings.run(&[
                "set",
                &schema,
                "binding",
                &quote(&gnome_accelerator(b.accelerator)),
            ])?;
            paths.push(path);
        }
    }
    // Last, so GNOME never sees a half-written shortcut.
    set_list(settings, &paths)
}

fn uninstall(settings: &mut dyn Settings) -> Result<(), String> {
    let mut paths = list(settings)?;
    paths.retain(|p| !p.starts_with(PATH_PREFIX));
    set_list(settings, &paths)?;
    for b in DEFAULT_BINDINGS {
        settings.run(&["reset-recursively", &schema_at(&path_of(b.action))])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const USER_PATH: &str =
        "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/";

    /// In-memory settings, keyed by `(schema, key)`.
    #[derive(Default)]
    struct Fake(HashMap<(String, String), String>);

    impl Fake {
        fn with_user_shortcut(binding: &str) -> Self {
            let mut fake = Self::default();
            let schema = schema_at(USER_PATH);
            for (schema, key, value) in [
                (MEDIA_KEYS, LIST_KEY, format!("['{USER_PATH}']")),
                (&schema, "name", "'Terminal'".into()),
                (&schema, "binding", quote(binding)),
            ] {
                fake.0.insert((schema.into(), key.into()), value);
            }
            fake
        }
    }

    impl Settings for Fake {
        fn run(&mut self, args: &[&str]) -> Result<String, String> {
            match args {
                ["get", schema, key] => {
                    let empty = if *key == LIST_KEY { "@as []" } else { "''" };
                    let found = self.0.get(&(schema.to_string(), key.to_string()));
                    Ok(found.cloned().unwrap_or_else(|| empty.into()))
                }
                ["set", schema, key, value] => {
                    self.0
                        .insert((schema.to_string(), key.to_string()), value.to_string());
                    Ok(String::new())
                }
                ["reset-recursively", schema] => {
                    self.0.retain(|(s, _), _| s != schema);
                    Ok(String::new())
                }
                other => Err(format!("unexpected {other:?}")),
            }
        }
    }

    #[test]
    fn install_keeps_user_shortcuts_and_uninstall_restores_them() {
        let mut s = Fake::with_user_shortcut("<Super>t");
        let before = s.0.clone();
        let setup = read_setup(&mut s, "/opt/app").unwrap();
        assert_eq!(setup.support, HotkeySupport::DesktopPending);

        install(&mut s, "/opt/app").unwrap();
        let paths = list(&mut s).unwrap();
        assert_eq!(paths.len(), 1 + DEFAULT_BINDINGS.len());
        assert_eq!(paths[0], USER_PATH);
        let setup = read_setup(&mut s, "/opt/app").unwrap();
        assert_eq!(setup.support, HotkeySupport::DesktopReady);
        assert!(setup.failures.is_empty());

        uninstall(&mut s).unwrap();
        assert_eq!(s.0, before);
    }

    #[test]
    fn reinstalling_updates_the_path_but_keeps_a_custom_accelerator() {
        let mut s = Fake::default();
        install(&mut s, "/old/app").unwrap();
        let path = path_of(HotkeyAction::TogglePause);
        s.run(&["set", &schema_at(&path), "binding", "'<Super>F9'"])
            .unwrap();
        assert_eq!(
            read_setup(&mut s, "/new/app").unwrap().support,
            HotkeySupport::DesktopPending
        );

        install(&mut s, "/new/app").unwrap();
        assert_eq!(
            read_setup(&mut s, "/new/app").unwrap().support,
            HotkeySupport::DesktopReady
        );
        assert_eq!(value(&mut s, &path, "binding").unwrap(), "<Super>F9");
        assert_eq!(list(&mut s).unwrap().len(), DEFAULT_BINDINGS.len());
    }

    #[test]
    fn reports_accelerators_taken_by_the_user() {
        let mut s = Fake::with_user_shortcut("<Alt><Primary>P");
        let failures = read_setup(&mut s, "/opt/app").unwrap().failures;
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].accelerator, "Ctrl+Alt+P");
        assert!(failures[0].reason.contains("Terminal"));

        // Picking another accelerator in GNOME resolves it.
        install(&mut s, "/opt/app").unwrap();
        assert_eq!(read_setup(&mut s, "/opt/app").unwrap().failures.len(), 1);
        let schema = schema_at(&path_of(HotkeyAction::TogglePause));
        s.run(&["set", &schema, "binding", "'<Super>F9'"]).unwrap();
        assert!(read_setup(&mut s, "/opt/app").unwrap().failures.is_empty());
    }

    #[test]
    fn paths_with_spaces_and_quotes_survive() {
        let mut s = Fake::default();
        let exe = "/home/ana/It's mine/app";
        install(&mut s, exe).unwrap();
        assert_eq!(
            read_setup(&mut s, exe).unwrap().support,
            HotkeySupport::DesktopReady
        );
        assert_eq!(
            command_line(exe, HotkeyAction::TogglePause),
            r"'/home/ana/It'\''s mine/app' --action=toggle-pause"
        );
    }

    #[test]
    fn parses_gvariant_text() {
        assert!(parse_strings("@as []").is_empty());
        assert_eq!(parse_strings("['a', 'b']"), ["a", "b"]);
        assert_eq!(parse_strings(r#""it's""#), ["it's"]);
    }

    #[test]
    fn accelerators_use_gnome_syntax() {
        let all: Vec<String> = DEFAULT_BINDINGS
            .iter()
            .map(|b| gnome_accelerator(b.accelerator))
            .collect();
        assert_eq!(
            all,
            [
                "<Control><Alt>space",
                "<Control><Alt>p",
                "<Control><Alt>Return"
            ]
        );
    }

    #[test]
    fn detects_gnome_variants() {
        assert!(is_gnome("ubuntu:GNOME"));
        assert!(is_gnome("GNOME"));
        assert!(!is_gnome("KDE"));
    }
}
