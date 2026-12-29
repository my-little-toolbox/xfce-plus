//! Sound theme, in the freedesktop format read by libcanberra.

use std::path::{Path, PathBuf};

use xfce_plus::sound;

type Files = Vec<(PathBuf, Vec<u8>)>;

/// GTK module that plays the sounds of windows, menus and dialogs. XFCE does
/// not load it by default.
const MODULE: &str = "canberra-gtk-module";

/// freedesktop names of the events of `SOUND_EVENTS`.
const EVENT_NAMES: [&[&str]; 17] = [
    &[LOGIN],
    &[LOGOUT],
    &["bell", "bell-window-system", "audio-volume-change"],
    &["dialog-information"],
    &["dialog-warning"],
    &["dialog-question"],
    &["dialog-error"],
    &["dialog-error-serious"],
    &["trash-empty"],
    &["window-maximized"],
    &["window-minimized"],
    &["window-unminimized"],
    &["window-unmaximized"],
    &["menu-popup"],
    &["menu-click"],
    &["window-new"],
    &["window-close"],
];
const LOGIN: &str = "desktop-login";
const LOGOUT: &str = "desktop-logout";
/// Autostart entries: name, sound, and when the session runs it (`RunHook`).
const HOOKS: [(&str, &str, u8); 2] = [
    ("xfce-plus-login.desktop", LOGIN, 0),
    ("xfce-plus-logout.desktop", LOGOUT, 1),
];

pub fn event_names() -> impl Iterator<Item = &'static str> {
    EVENT_NAMES.into_iter().flatten().copied()
}

/// Sounds in `SOUND_EVENTS` order. As in Windows, events without one are
/// silent. Those that Windows does not have come from `parent`.
pub fn sound_theme(name: &str, parent: &str, sounds: &[Option<Vec<u8>>]) -> Result<Files, String> {
    let mut files = Files::new();
    for (sound, names) in sounds.iter().zip(EVENT_NAMES) {
        let (extension, bytes) = match sound {
            Some(bytes) => ("wav", sound::to_pcm(bytes.clone())?),
            None => ("disabled", Vec::new()),
        };
        for name in names {
            files.push((format!("stereo/{name}.{extension}").into(), bytes.clone()));
        }
    }
    let index = format!(
        "[Sound Theme]\nName={name}\nComment=Written by xfce-plus\nInherits={parent}\n\
         Directories=stereo\n\n[stereo]\nOutputProfile=stereo\n"
    );
    files.push(("index.theme".into(), index.into_bytes()));
    Ok(files)
}

/// Theme to inherit from. libcanberra ignores a whole theme when its parent is
/// missing, and "default", the usual setting, is not a real theme.
pub fn existing_theme<'a>(name: &'a str, user: &Path) -> &'a str {
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|list| !list.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let exists = std::env::split_paths(&system)
        .map(|directory| directory.join("sounds"))
        .chain([user.to_owned()])
        .any(|directory| directory.join(name).join("index.theme").is_file());
    if exists { name } else { "freedesktop" }
}

/// Adds the module to the list of those loaded by GTK programs.
pub fn with_module(current: Option<String>) -> String {
    let current = current.unwrap_or_default();
    let mut modules: Vec<&str> = current.split(':').filter(|name| !name.is_empty()).collect();
    if !modules.contains(&MODULE) {
        modules.push(MODULE);
    }
    modules.join(":")
}

pub fn hook_files(autostart: &Path) -> [PathBuf; 2] {
    HOOKS.map(|(file, _, _)| autostart.join(file))
}

/// Makes the session play the sounds of its start and end, which nothing in
/// XFCE does. `theme` is the folder of the sound theme.
pub fn install_hooks(autostart: &Path, theme: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(autostart)?;
    for ((_, sound, hook), entry) in HOOKS.into_iter().zip(hook_files(autostart)) {
        let file = theme.join(format!("stereo/{sound}.wav"));
        if file.exists() {
            let command = format!("{} {}", sound::player(), quoted(&file));
            let text = format!(
                "[Desktop Entry]\nType=Application\nName=xfce-plus: {sound}\n\
                 Comment=Plays a sound of the desktop theme\nExec={command}\n\
                 OnlyShowIn=XFCE;\nRunHook={hook}\nTerminal=false\nStartupNotify=false\n"
            );
            std::fs::write(entry, text)?;
        } else if entry.exists() {
            std::fs::remove_file(entry)?;
        }
    }
    Ok(())
}

/// Argument of an `Exec` line. Backslashes are escaped twice: as an argument,
/// then as a value of the file.
fn quoted(path: &Path) -> String {
    let mut text = String::from('"');
    for character in path.to_string_lossy().chars() {
        match character {
            '"' | '`' | '$' => text.extend(["\\\\", character.encode_utf8(&mut [0; 4])]),
            '\\' => text += r"\\\\",
            '%' => text += "%%",
            _ => text.push(character),
        }
    }
    text + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modules_are_kept() {
        assert_eq!(with_module(None), MODULE);
        assert_eq!(with_module(Some(MODULE.to_owned())), MODULE);
        assert_eq!(with_module(Some("a:b".to_owned())), format!("a:b:{MODULE}"));
    }

    #[test]
    fn silent_events_are_disabled() {
        let files = sound_theme("x", "Parent", &[None]).unwrap();
        assert_eq!(files[0].0, Path::new("stereo/desktop-login.disabled"));
        let index = std::str::from_utf8(&files[1].1).unwrap();
        assert!(index.contains("Inherits=Parent\n"));
    }

    #[test]
    fn missing_parents_are_replaced() {
        let missing = Path::new("/nonexistent");
        assert_eq!(existing_theme("no-such-theme", missing), "freedesktop");
    }

    #[test]
    fn paths_are_quoted() {
        assert_eq!(quoted(Path::new("/a b/50%$")), r#""/a b/50%%\\$""#);
    }

    /// Writes the sounds of the installed themes in the folder
    /// `XFCE_PLUS_SOUNDS`: as played by this application, and converted.
    #[test]
    #[ignore = "needs installed themes"]
    fn export_sounds() {
        let Some(output) = std::env::var_os("XFCE_PLUS_SOUNDS").map(std::path::PathBuf::from)
        else {
            return;
        };
        let directory = crate::library::directory().unwrap();
        for (number, entry) in crate::library::scan(&directory).iter().enumerate() {
            let Ok(theme) = crate::parse::load(&entry.path, &entry.name) else {
                continue;
            };
            for file in theme.sounds.iter().flatten() {
                let bytes = crate::parse::file(&entry.path, file).unwrap();
                let pcm = sound::to_pcm(bytes.clone()).expect(file);
                let name = format!("{number}-{}", crate::parse::base_name(file));
                std::fs::write(output.join(&name), sound::repair(bytes)).unwrap();
                std::fs::write(output.join(name + ".pcm"), pcm).unwrap();
            }
        }
    }
}
