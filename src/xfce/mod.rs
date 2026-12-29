//! Applies themes to XFCE through a single set of themes named "xfce-plus",
//! rewritten each time so that the lists of XFCE stay short.

mod cleanup;
mod icons;
mod pulse;
mod savers;
mod settings;
mod sounds;
mod theme;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use eframe::egui::{self, Color32};

use crate::art::contrast;
use crate::library::Entry;
use crate::parse::{self, Assets};
use crate::theme::Colors;
pub use cleanup::Cleaning;
use settings::Setting;

/// Name of the GTK, window manager, icon and sound themes.
const NAME: &str = "xfce-plus";
const POINTERS_NAME: &str = "xfce-plus-cursors";
/// Added to a name, designates the same folder. Programs only reload a theme
/// when its name changes: going through this alias makes them read the new
/// files, without showing any other theme in between.
const ALIAS_SUFFIX: &str = "/.";
/// Leaves time for running programs to notice the alias.
const RELOAD_DELAY: Duration = Duration::from_millis(400);
/// Remembers the applied colors, and marks the folder as ours.
const STATE: &str = "xfce-plus.theme";
/// Puts back the settings found before the first change.
const SCRIPT: &str = "restore.sh";

const GTK_THEME: Setting = ("xsettings", "/Net/ThemeName");
const WINDOW_THEME: Setting = ("xfwm4", "/general/theme");
const ICON_THEME: Setting = ("xsettings", "/Net/IconThemeName");
const POINTER_THEME: Setting = ("xsettings", "/Gtk/CursorThemeName");
const SOUND_THEME: Setting = ("xsettings", "/Net/SoundThemeName");
const GTK_MODULES: Setting = ("xsettings", "/Gtk/Modules");
/// Sounds of windows and dialogs, then of menus.
const SOUND_SWITCHES: [Setting; 2] = [
    ("xsettings", "/Net/EnableEventSounds"),
    ("xsettings", "/Net/EnableInputFeedbackSounds"),
];
const DESKTOP: &str = "xfce4-desktop";

/// Values of `image-style`.
const NO_IMAGE: &str = "0";
const TILED: &str = "2";
const ZOOMED: &str = "5";

/// What to apply.
#[derive(Clone, Copy)]
pub struct Parts {
    pub screen_saver: bool,
    /// Whether screen savers play their sounds.
    pub saver_sounds: bool,
    pub sounds: bool,
    pub pointers: bool,
    pub wallpaper: bool,
    pub icons: bool,
    pub colors: bool,
}

fn home() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
}

/// Folder given by a variable, or its usual place in the home folder.
fn user_directory(variable: &str, default: &str) -> io::Result<PathBuf> {
    let data = std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    Ok(match data {
        Some(path) => path,
        None => home()?.join(default),
    })
}

/// `~/.local/share`, unless set otherwise.
pub fn user_data() -> io::Result<PathBuf> {
    user_directory("XDG_DATA_HOME", ".local/share")
}

/// Files kept by the application: `~/.local/share/xfce-plus`.
fn data_directory() -> io::Result<PathBuf> {
    Ok(user_data()?.join("xfce-plus"))
}

fn autostart() -> io::Result<PathBuf> {
    Ok(user_directory("XDG_CONFIG_HOME", ".config")?.join("autostart"))
}

fn state(name: &str, colors: &Colors) -> String {
    let mut text = format!("; Written by xfce-plus for the theme: {name}\r\n");
    text += "[Control Panel\\Colors]\r\n";
    for (_, key, color) in theme::named(colors) {
        text += &format!("{key}={} {} {}\r\n", color.r(), color.g(), color.b());
    }
    text
}

/// Replaces a generated theme. Files are prepared aside, so that a failure
/// leaves the previous version untouched.
fn install(themes: &Path, name: &str, files: &[(PathBuf, Vec<u8>)]) -> io::Result<()> {
    let target = themes.join(name);
    let exists = target.symlink_metadata().is_ok();
    if exists && (target.is_symlink() || !target.join(STATE).is_file()) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} was not created by xfce-plus", target.display()),
        ));
    }
    std::fs::create_dir_all(themes)?;
    let id = std::process::id();
    let new = themes.join(format!(".{name}-new-{id}"));
    let old = themes.join(format!(".{name}-old-{id}"));
    let result = write(&new, files).and_then(|()| {
        if exists {
            std::fs::rename(&target, &old)?;
        }
        std::fs::rename(&new, &target).inspect_err(|_| {
            if exists {
                let _ = std::fs::rename(&old, &target);
            }
        })
    });
    let _ = std::fs::remove_dir_all(if result.is_ok() { &old } else { &new });
    result
}

fn write(directory: &Path, files: &[(PathBuf, Vec<u8>)]) -> io::Result<()> {
    for (path, bytes) in files {
        let path = directory.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, bytes)?;
    }
    Ok(())
}

fn gtk_theme(name: &str, colors: &Colors) -> io::Result<Vec<(PathBuf, Vec<u8>)>> {
    let mut files = theme::render(colors)?;
    files.push((STATE.into(), state(name, colors).into_bytes()));
    let index = format!(
        "[Desktop Entry]\nType=X-GNOME-Metatheme\nName={NAME}\nComment={name}\n\n\
         [X-GNOME-Metatheme]\nGtkTheme={NAME}\n"
    );
    files.push(("index.theme".into(), index.into_bytes()));
    Ok(files)
}

/// Theme that provides what ours lacks: the one used before it.
fn parent_theme(setting: Setting, name: &str, directory: &Path) -> String {
    let current = settings::get(setting)
        .map(|theme| theme.trim_end_matches(ALIAS_SUFFIX).to_owned())
        .filter(|theme| !theme.is_empty() && theme != name);
    current
        .or_else(|| {
            let index = std::fs::read_to_string(directory.join(name).join("index.theme")).ok()?;
            let parent = index
                .lines()
                .find_map(|line| line.strip_prefix("Inherits="))?;
            Some(parent.to_owned())
        })
        .unwrap_or_else(|| "hicolor".to_owned())
}

/// Color in the form used by the settings of the desktop.
fn channels(color: Color32) -> [String; 4] {
    color
        .to_array()
        .map(|value| format!("{:.6}", f32::from(value) / 255.0))
}

/// Puts the labels of desktop icons on the background color, as Windows does.
fn apply_labels(colors: &Colors) -> Result<(), String> {
    let text = contrast(colors.background);
    for (name, color) in [("background", colors.background), ("text", text)] {
        let color = channels(color);
        let color: Vec<&str> = color.iter().map(String::as_str).collect();
        let property = format!("/desktop-icons/label-{name}-color");
        settings::set((DESKTOP, &property), "double", &color)?;
        let property = format!("/desktop-icons/use-custom-label-{name}-color");
        settings::set((DESKTOP, &property), "bool", &["true"])?;
    }
    Ok(())
}

fn is_wallpaper_copy(file: &Path) -> bool {
    file.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("wallpaper-"))
}

/// Copies the wallpaper, so that it survives changes in the library, and shows
/// it on every monitor. Themes without one get their plain background color.
fn apply_wallpaper(assets: &Assets, colors: &Colors, backdrops: &[String]) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let directory = data_directory().map_err(text)?;
    let mut image = None;
    if let Some((extension, bytes)) = &assets.wallpaper {
        // The desktop only reloads files whose name changes.
        let current = settings::get((DESKTOP, &format!("{}/last-image", backdrops[0])));
        let name = |number: u32| directory.join(format!("wallpaper-{number}.{extension}"));
        let stale = |path: &PathBuf| current.as_deref() == Some(&*path.to_string_lossy());
        let path = Some(name(1)).filter(|path| !stale(path)).unwrap_or(name(2));
        std::fs::write(&path, bytes).map_err(text)?;
        image = Some(path);
    }
    let color = channels(colors.background);
    let color: Vec<&str> = color.iter().map(String::as_str).collect();
    let style = match (&image, assets.tiled) {
        (None, _) => NO_IMAGE,
        (Some(_), true) => TILED,
        (Some(_), false) => ZOOMED,
    };
    for backdrop in backdrops {
        let set = |name: &str, kind: &str, values: &[&str]| {
            settings::set((DESKTOP, &format!("{backdrop}/{name}")), kind, values)
        };
        set("color-style", "int", &["0"])?;
        set("rgba1", "double", &color)?;
        set("image-style", "int", &[style])?;
        if let Some(path) = &image {
            set("last-image", "string", &[&path.to_string_lossy()])?;
        }
    }
    // Forget the previous copy.
    if let (Some(kept), Ok(files)) = (&image, std::fs::read_dir(&directory)) {
        for file in files.flatten().map(|file| file.path()) {
            if is_wallpaper_copy(&file) && file != *kept {
                let _ = std::fs::remove_file(file);
            }
        }
    }
    Ok(())
}

fn save_previous_settings(backdrops: &[String], screen_saver: bool) -> io::Result<()> {
    let mut list = vec![
        (GTK_THEME.0, GTK_THEME.1.to_owned(), "string"),
        (WINDOW_THEME.0, WINDOW_THEME.1.to_owned(), "string"),
        (ICON_THEME.0, ICON_THEME.1.to_owned(), "string"),
        (POINTER_THEME.0, POINTER_THEME.1.to_owned(), "string"),
        (SOUND_THEME.0, SOUND_THEME.1.to_owned(), "string"),
        (GTK_MODULES.0, GTK_MODULES.1.to_owned(), "string"),
    ];
    list.extend(SOUND_SWITCHES.map(|(channel, name)| (channel, name.to_owned(), "bool")));
    for name in ["background", "text"] {
        let color = format!("/desktop-icons/label-{name}-color");
        let switch = format!("/desktop-icons/use-custom-label-{name}-color");
        list.extend([(DESKTOP, color, "double"), (DESKTOP, switch, "bool")]);
    }
    for backdrop in backdrops {
        for (name, kind) in [
            ("color-style", "int"),
            ("rgba1", "double"),
            ("image-style", "int"),
            ("last-image", "string"),
        ] {
            list.push((DESKTOP, format!("{backdrop}/{name}"), kind));
        }
    }
    if screen_saver {
        for ((channel, name), kind) in [(savers::LIST, "string"), (savers::MODE, "int")] {
            list.push((channel, name.to_owned(), kind));
        }
    }
    let directory = data_directory()?;
    std::fs::create_dir_all(&directory)?;
    let mut commands: Vec<String> = sounds::hook_files(&autostart()?)
        .map(|file| format!("rm -f {}", settings::quote(&file.to_string_lossy())))
        .to_vec();
    let script = directory.join(SCRIPT);
    if screen_saver {
        let current = std::fs::read_to_string(&script).unwrap_or_default();
        commands.extend(savers::save_xscreensaver(&directory, &current)?);
    }
    settings::save_script(&script, &list, &commands)
}

fn apply(path: &Path, name: &str, colors: &Colors, parts: Parts) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let home = home().map_err(text)?;
    let assets = parse::assets(path)?;
    let backdrops = settings::backdrops(&settings::monitors());
    save_previous_settings(&backdrops, parts.screen_saver).map_err(text)?;

    let mut changed: Vec<(Setting, &str)> = Vec::new();
    if parts.colors {
        let files = gtk_theme(name, colors).map_err(text)?;
        install(&home.join(".themes"), NAME, &files).map_err(text)?;
        changed.extend([(GTK_THEME, NAME), (WINDOW_THEME, NAME)]);
    }
    let icons = home.join(".icons");
    let mark = (PathBuf::from(STATE), state(name, colors).into_bytes());
    if parts.icons {
        let parent = parent_theme(ICON_THEME, NAME, &icons);
        let mut files = icons::icon_theme(NAME, &parent, &assets.icons)?;
        files.push(mark.clone());
        install(&icons, NAME, &files).map_err(text)?;
        changed.push((ICON_THEME, NAME));
    }
    if parts.pointers {
        let parent = parent_theme(POINTER_THEME, POINTERS_NAME, &icons);
        let mut files = icons::pointer_theme(POINTERS_NAME, &parent, &assets.pointers);
        files.push(mark.clone());
        install(&icons, POINTERS_NAME, &files).map_err(text)?;
        changed.push((POINTER_THEME, POINTERS_NAME));
    }
    if parts.sounds {
        let directory = user_data().map_err(text)?.join("sounds");
        let parent = parent_theme(SOUND_THEME, NAME, &directory);
        let parent = sounds::existing_theme(&parent, &directory);
        let mut files = sounds::sound_theme(NAME, parent, &assets.sounds)?;
        files.push(mark.clone());
        install(&directory, NAME, &files).map_err(text)?;
        let autostart = autostart().map_err(text)?;
        sounds::install_hooks(&autostart, &directory.join(NAME)).map_err(text)?;
        let modules = sounds::with_module(settings::get(GTK_MODULES));
        settings::set(GTK_MODULES, "string", &[&modules])?;
        for switch in SOUND_SWITCHES {
            settings::set(switch, "bool", &["true"])?;
        }
        changed.push((SOUND_THEME, NAME));
    }
    if parts.wallpaper && !backdrops.is_empty() {
        apply_wallpaper(&assets, colors, &backdrops)?;
    }

    if parts.wallpaper || parts.colors {
        apply_labels(colors)?;
    }

    let mut result = Ok(());
    for suffix in [ALIAS_SUFFIX, ""] {
        for (setting, name) in &changed {
            // Go on after an error, to never leave an alias behind.
            result = result.and(settings::set(
                *setting,
                "string",
                &[&format!("{name}{suffix}")],
            ));
        }
        if !suffix.is_empty() {
            std::thread::sleep(RELOAD_DELAY);
        }
    }
    if parts.sounds {
        // Without a sound server, there is nothing to forget.
        let _ = pulse::forget_samples(sounds::event_names());
    }
    // Last: the rest is applied even if the password is refused.
    if parts.screen_saver {
        result = result.and(savers::apply(path, name, parts.saver_sounds));
    }
    result
}

/// Whether the installed screen savers play their sounds.
pub fn has_saver_sounds() -> bool {
    savers::have_sounds()
}

/// Colors of the last applied theme, if XFCE still uses it.
pub fn applied_colors() -> Option<Colors> {
    if settings::get(GTK_THEME)? != NAME {
        return None;
    }
    parse::colors_of(&home().ok()?.join(".themes").join(NAME).join(STATE))
}

/// Runs a task in another thread, then refreshes the window.
fn in_background(
    ctx: &egui::Context,
    task: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Receiver<Result<(), String>> {
    let (sender, receiver) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = sender.send(task());
        ctx.request_repaint();
    });
    receiver
}

fn poll(receiver: &Receiver<Result<(), String>>) -> Option<Result<(), String>> {
    match receiver.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Err("internal error".to_owned())),
    }
}

/// A theme being applied by another thread.
pub struct Applying {
    receiver: Receiver<Result<(), String>>,
    /// New colors of the desktop, unless they were left alone.
    pub colors: Option<Colors>,
    pub then_quit: bool,
}

impl Applying {
    pub fn start(
        ctx: &egui::Context,
        entry: &Entry,
        colors: Colors,
        parts: Parts,
        then_quit: bool,
    ) -> Self {
        let (name, path) = (entry.name.clone(), entry.path.clone());
        Self {
            receiver: in_background(ctx, move || apply(&path, &name, &colors, parts)),
            colors: parts.colors.then_some(colors),
            then_quit,
        }
    }

    /// Returns the result once it is available.
    pub fn poll(&self) -> Option<Result<(), String>> {
        poll(&self.receiver)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::CLASSIC;

    fn directory(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("xfce-plus-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        path
    }

    #[test]
    fn install_replaces_its_own_theme() {
        let themes = directory("install");
        let mut colors = CLASSIC;
        install(&themes, NAME, &gtk_theme("One", &colors).unwrap()).unwrap();
        colors.button_face = egui::Color32::from_rgb(1, 2, 3);
        install(&themes, NAME, &gtk_theme("Two", &colors).unwrap()).unwrap();
        let read = parse::colors_of(&themes.join(NAME).join(STATE)).unwrap();
        let entries = std::fs::read_dir(&themes).unwrap().count();
        std::fs::remove_dir_all(&themes).unwrap();
        assert!(read == colors);
        assert_eq!(entries, 1);
    }

    #[test]
    fn install_keeps_foreign_themes() {
        let themes = directory("foreign");
        std::fs::create_dir_all(themes.join(NAME)).unwrap();
        std::fs::write(themes.join(NAME).join("mine"), b"").unwrap();
        assert!(install(&themes, NAME, &gtk_theme("One", &CLASSIC).unwrap()).is_err());
        let kept = themes.join(NAME).join("mine").is_file();
        std::fs::remove_dir_all(&themes).unwrap();
        assert!(kept);
    }
}
