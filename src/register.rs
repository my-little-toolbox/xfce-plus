//! Registers the AppImage in the desktop when it starts: icon, launcher of the
//! applications menu, and entry of the XFCE settings manager, which lists
//! launchers by category.
//!
//! The launcher remembers the AppImage and version that wrote it. It is only
//! written again when one of them changes, so that changes made by the user
//! are kept. A launcher without this mark is not ours and is never replaced.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const LAUNCHER: &str = "applications/xfce-plus.desktop";
const ICON: &str = "icons/hicolor/scalable/apps/xfce-plus.svg";
/// Key of the launcher: the AppImage that wrote it.
const MARK: &str = "X-XfcePlus-AppImage";
const VERSION_MARK: &str = "X-AppImage-Version";

const TEMPLATE: &str = include_str!("../packaging/linux/xfce-plus.desktop");
const ICON_BYTES: &[u8] = include_bytes!("../assets/icons/xfce-plus.svg");

/// Registers the running AppImage, if not already done. Programs built from
/// the sources are left out.
pub fn register() -> io::Result<()> {
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    let exe = std::env::current_exe()?;
    match running_appimage(&exe, variable("APPIMAGE"), variable("APPDIR")) {
        Some(appimage) => install(&appimage, &crate::xfce::user_data()?),
        None => Ok(()),
    }
}

/// These variables are inherited: those of another AppImage, from which this
/// program was started, do not count.
fn running_appimage(
    exe: &Path,
    appimage: Option<PathBuf>,
    appdir: Option<PathBuf>,
) -> Option<PathBuf> {
    exe.starts_with(appdir?).then_some(appimage?)
}

fn install(appimage: &Path, data: &Path) -> io::Result<()> {
    let launcher = data.join(LAUNCHER);
    let current = match fs::read(&launcher) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(describe(&launcher, error)),
    };
    let path = launchable(appimage)?;
    let mut up_to_date = false;
    if let Some(current) = &current {
        let Some(owner) = value(current, MARK) else {
            return Ok(());
        };
        up_to_date =
            owner == path && value(current, VERSION_MARK) == Some(env!("CARGO_PKG_VERSION"));
    }
    // The icon first: the launcher never shows without it.
    let icon = data.join(ICON);
    if !up_to_date || !icon.exists() {
        write(&icon, ICON_BYTES)?;
        // GTK ignores an icon cache older than its folder.
        let _ = File::open(data.join("icons/hicolor"))
            .and_then(|folder| folder.set_modified(SystemTime::now()));
    }
    if !up_to_date {
        write(&launcher, entry(path).as_bytes())?;
    }
    Ok(())
}

/// Path of the AppImage, unless `Exec` would need to escape it.
fn launchable(appimage: &Path) -> io::Result<&str> {
    appimage
        .to_str()
        .filter(|path| !path.contains(['"', '`', '$', '\\', '%']))
        .filter(|path| !path.contains(char::is_control))
        .ok_or_else(|| {
            let message = format!("unsupported character in {}", appimage.display());
            io::Error::new(io::ErrorKind::InvalidInput, message)
        })
}

fn value<'a>(launcher: &'a str, key: &str) -> Option<&'a str> {
    launcher
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
}

fn entry(appimage: &str) -> String {
    let mut text = String::new();
    for line in TEMPLATE.lines().filter(|line| !line.starts_with('#')) {
        if line.starts_with("Exec=") {
            // The desktop hides the launcher once the AppImage is deleted.
            // XFCE always hides it if this path contains a space.
            if !appimage.contains(char::is_whitespace) {
                text += &format!("TryExec={appimage}\n");
            }
            text += &format!("Exec=\"{appimage}\"\n");
        } else {
            text += &format!("{line}\n");
        }
    }
    let version = env!("CARGO_PKG_VERSION");
    text + &format!("{VERSION_MARK}={version}\n{MARK}={appimage}\n")
}

/// Goes through a temporary file: the desktop never reads half a launcher.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = path.with_extension(format!("new-{}", std::process::id()));
    let result = fs::create_dir_all(path.parent().unwrap_or(path))
        .and_then(|()| fs::write(&new, bytes))
        .and_then(|()| fs::rename(&new, path));
    result.map_err(|error| {
        let _ = fs::remove_file(&new);
        describe(path, error)
    })
}

fn describe(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a test in its own data folder.
    fn with_data(name: &str, test: impl FnOnce(&Path)) {
        let id = std::process::id();
        let data = std::env::temp_dir().join(format!("xfce-plus-register-{name}-{id}"));
        let _ = fs::remove_dir_all(&data);
        test(&data);
        let _ = fs::remove_dir_all(&data);
    }

    fn launcher(data: &Path) -> String {
        fs::read_to_string(data.join(LAUNCHER)).unwrap()
    }

    #[test]
    fn registers_in_the_settings_manager() {
        with_data("new", |data| {
            install(Path::new("/My Apps/plus.AppImage"), data).unwrap();
            let text = launcher(data);
            assert_eq!(value(&text, "Exec"), Some("\"/My Apps/plus.AppImage\""));
            assert_eq!(value(&text, "TryExec"), None);
            let categories = value(&text, "Categories").unwrap();
            assert!(categories.contains("X-XFCE-SettingsDialog;"));
            assert!(categories.contains("X-XFCE-PersonalSettings;"));
            assert!(data.join(ICON).is_file());
        });
    }

    #[test]
    fn follows_the_appimage_but_keeps_user_changes() {
        with_data("again", |data| {
            install(Path::new("/one"), data).unwrap();
            let edited = launcher(data) + "NoDisplay=true\n";
            fs::write(data.join(LAUNCHER), &edited).unwrap();
            fs::remove_file(data.join(ICON)).unwrap();
            install(Path::new("/one"), data).unwrap();
            assert_eq!(launcher(data), edited);
            assert!(data.join(ICON).is_file());
            install(Path::new("/two"), data).unwrap();
            assert_eq!(value(&launcher(data), "Exec"), Some("\"/two\""));
            assert_eq!(value(&launcher(data), "TryExec"), Some("/two"));
        });
    }

    #[test]
    fn keeps_foreign_launchers() {
        with_data("foreign", |data| {
            write(&data.join(LAUNCHER), b"[Desktop Entry]\nExec=mine\n").unwrap();
            install(Path::new("/one"), data).unwrap();
            assert_eq!(value(&launcher(data), "Exec"), Some("mine"));
        });
    }

    #[test]
    fn refuses_paths_that_need_escaping() {
        with_data("escape", |data| {
            assert!(install(Path::new("/a$b"), data).is_err());
            assert!(!data.join(LAUNCHER).exists());
        });
    }

    #[test]
    fn ignores_the_variables_of_another_appimage() {
        let find = |exe| {
            running_appimage(
                Path::new(exe),
                Some("/apps/x.AppImage".into()),
                Some("/tmp/.mount_x".into()),
            )
        };
        assert!(find("/tmp/.mount_x/usr/bin/xfce-plus").is_some());
        assert!(find("/home/me/target/release/xfce-plus").is_none());
    }
}
