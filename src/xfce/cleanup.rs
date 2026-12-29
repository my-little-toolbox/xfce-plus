//! Removes everything Apply created, and puts back the previous settings.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use eframe::egui;

use super::settings::{self, Setting};
use super::{
    ALIAS_SUFFIX, DESKTOP, GTK_THEME, ICON_THEME, NAME, POINTER_THEME, POINTERS_NAME, RELOAD_DELAY,
    SCRIPT, SOUND_THEME, STATE, WINDOW_THEME, autostart, data_directory, home, in_background, poll,
    pulse, savers, sounds, user_data,
};

const THEMES: [(Setting, &str); 5] = [
    (GTK_THEME, NAME),
    (WINDOW_THEME, NAME),
    (ICON_THEME, NAME),
    (POINTER_THEME, POINTERS_NAME),
    (SOUND_THEME, NAME),
];

/// Settings first: files are only deleted once nothing uses them. The saved
/// settings go last, so that a failed cleanup can be tried again.
fn clean() -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let home = home().map_err(text)?;
    let data = data_directory().map_err(text)?;
    let sounds_directory = user_data().map_err(text)?.join("sounds");
    let hooks = sounds::hook_files(&autostart().map_err(text)?);

    settings::check()?;
    let script = data.join(SCRIPT);
    if script.is_file() {
        settings::run_script(&script)?;
    }
    forget_our_files(&data)?;
    // Leaves time for running programs to stop using the files.
    std::thread::sleep(RELOAD_DELAY);

    let icons = home.join(".icons");
    for (themes, name) in [
        (&home.join(".themes"), NAME),
        (&icons, NAME),
        (&icons, POINTERS_NAME),
        (&sounds_directory, NAME),
    ] {
        remove_theme(&themes.join(name)).map_err(text)?;
    }
    for hook in hooks {
        remove_file(&hook).map_err(text)?;
    }
    savers::remove().map_err(text)?;
    savers::remove_saved(&data).map_err(text)?;
    remove_data(&data).map_err(text)?;
    // Without a sound server, there is nothing to forget.
    let _ = pulse::forget_samples(sounds::event_names());
    // Last: the rest is removed even if the password is refused.
    savers::remove_program()
}

/// Resets to the defaults of the system the settings that still refer to our
/// files: nothing was saved, or what was saved already came from us.
fn forget_our_files(data: &Path) -> Result<(), String> {
    for (setting, name) in THEMES {
        if settings::get(setting).is_some_and(|value| value.trim_end_matches(ALIAS_SUFFIX) == name)
        {
            settings::reset(setting)?;
        }
    }
    if savers::is_selected() {
        settings::reset(savers::LIST)?;
        settings::reset(savers::MODE)?;
    }
    for backdrop in settings::backdrops(&[]) {
        let property = format!("{backdrop}/last-image");
        let image = settings::get((DESKTOP, &property));
        if image.is_some_and(|image| Path::new(&image).starts_with(data)) {
            settings::reset((DESKTOP, &property))?;
        }
    }
    Ok(())
}

/// Deletes a generated theme. One that is not ours is left alone.
fn remove_theme(theme: &Path) -> io::Result<()> {
    if theme.is_symlink() || !theme.join(STATE).is_file() {
        return Ok(());
    }
    std::fs::remove_dir_all(theme)
}

fn remove_file(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Deletes the wallpapers, then the saved settings. The folder goes with them,
/// unless it holds something else.
fn remove_data(data: &Path) -> io::Result<()> {
    let files: Vec<PathBuf> = match std::fs::read_dir(data) {
        Ok(files) => files.flatten().map(|file| file.path()).collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for file in files {
        if super::is_wallpaper_copy(&file) {
            remove_file(&file)?;
        }
    }
    remove_file(&data.join(SCRIPT))?;
    let _ = std::fs::remove_dir(data);
    Ok(())
}

/// A cleanup done by another thread.
pub struct Cleaning(Receiver<Result<(), String>>);

impl Cleaning {
    pub fn start(ctx: &egui::Context) -> Self {
        Self(in_background(ctx, clean))
    }

    /// Returns the result once it is available.
    pub fn poll(&self) -> Option<Result<(), String>> {
        poll(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_files_are_removed() {
        let id = std::process::id();
        let root = std::env::temp_dir().join(format!("xfce-plus-cleanup-{id}"));
        let _ = std::fs::remove_dir_all(&root);
        let files = [
            "ours/xfce-plus.theme",
            "ours/gtk-3.0/gtk.css",
            "foreign/index.theme",
            "data/restore.sh",
            "data/wallpaper-1.jpg",
            "data/notes.txt",
            "alone/restore.sh",
        ];
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        std::os::unix::fs::symlink(root.join("ours"), root.join("link")).unwrap();
        remove_theme(&root.join("link")).unwrap();
        let link_kept = root.join("ours").exists();
        for name in ["ours", "foreign", "missing"] {
            remove_theme(&root.join(name)).unwrap();
        }
        for name in ["data", "alone", "missing"] {
            remove_data(&root.join(name)).unwrap();
        }
        let kept: Vec<&str> = files
            .into_iter()
            .filter(|file| root.join(file).exists())
            .collect();
        let alone = root.join("alone").exists();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(link_kept);
        assert_eq!(kept, ["foreign/index.theme", "data/notes.txt"]);
        assert!(!alone);
    }
}
