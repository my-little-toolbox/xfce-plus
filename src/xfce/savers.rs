//! Screen savers of the themes, for xfce4-screensaver and XScreenSaver.
//!
//! Every one of the library is added to their lists. They are run by
//! `xfce-plus-saver`, copied like their files so that they survive changes in
//! the library, and an AppImage that is not mounted.
//!
//! xfce4-screensaver only runs the programs of a few folders of the system: this
//! one is also installed there, with the password of an administrator.

use std::ffi::OsStr;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::settings::{self, Setting};
use super::{data_directory, home, user_data};
use crate::{library, parse};
use xfce_plus::saver::{Kind, Program};

const PROGRAM: &str = "xfce-plus-saver";
/// Option of the program.
const SOUND: &str = "--sound ";
const FOLDER: &str = "screen-savers";
/// Extensions of folders, and of all the files in them.
const SLIDES: &str = "slides";
const SHAPES: &str = "shapes";
/// Starts the name of our launchers.
const PREFIX: &str = "xfce-plus-";
/// Starts the names shown in the lists, to find them easily.
const TITLE: &str = "XFCE Plus! ";
/// Added by the menu to the names of its launchers.
const MENU_PREFIX: &str = "screensavers-";

pub const LIST: Setting = ("xfce4-screensaver", "/saver/themes/list");
pub const MODE: Setting = ("xfce4-screensaver", "/saver/mode");
/// Always the same one, instead of a black screen or a random one.
const SINGLE: &str = "2";

/// A launcher that comes with xfce4-screensaver: its program is where ours goes.
const NEIGHBOR: &str = "/usr/share/applications/screensavers/xfce-floaters.desktop";

/// Settings of XScreenSaver, and our copy of them.
const OTHER_SETTINGS: &str = ".xscreensaver";
const OTHER_COPY: &str = "xscreensaver.saved";
const OTHER_DEFAULTS: [&str; 3] = [
    "/etc/X11/app-defaults/XScreenSaver",
    "/usr/share/X11/app-defaults/XScreenSaver",
    "/usr/lib/X11/app-defaults/XScreenSaver",
];

struct Saver {
    name: String,
    slug: String,
    program: Program,
}

/// Extension of the copied file or folder, and the option that tells how to play it.
fn format(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Scene => ("dll", ""),
        Kind::Blocks => ("picture", "--blocks "),
        Kind::Lens => ("picture", "--lens "),
        Kind::Tiles => ("picture", "--tiles "),
        Kind::Slides => (SLIDES, "--slides "),
        Kind::Shapes => (SHAPES, "--shapes "),
        Kind::Original => ("original", "--original "),
    }
}

fn launchers() -> io::Result<PathBuf> {
    Ok(user_data()?.join("applications/screensavers"))
}

fn slug(name: &str) -> String {
    let dashes: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let words: Vec<&str> = dashes.split('-').filter(|word| !word.is_empty()).collect();
    words.join("-")
}

/// Goes through a temporary file: a running screen saver keeps its own.
fn write(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let new = path.with_extension(format!("new-{}", std::process::id()));
    let result = std::fs::write(&new, bytes)
        .and_then(|()| std::fs::set_permissions(&new, PermissionsExt::from_mode(mode)))
        .and_then(|()| std::fs::rename(&new, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    result.map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}

/// Both lists give their commands to a parser of their own.
fn plain(path: &Path) -> io::Result<&str> {
    path.to_str()
        .filter(|path| !path.contains(['"', '\'', '`', '$', '\\', '%', '#']))
        .filter(|path| !path.contains(char::is_control))
        .ok_or_else(|| {
            let message = format!("unsupported character in {}", path.display());
            io::Error::new(io::ErrorKind::InvalidInput, message)
        })
}

/// Where xfce4-screensaver accepts our program, if it is installed.
fn system_program() -> Option<PathBuf> {
    let neighbor = std::fs::read_to_string(NEIGHBOR).ok()?;
    let command = neighbor
        .lines()
        .find_map(|line| line.strip_prefix("TryExec="))?;
    let path = Path::new(command.trim());
    path.is_absolute().then(|| path.with_file_name(PROGRAM))
}

/// Runs a command as an administrator: the desktop asks for the password.
fn as_administrator(arguments: &[&OsStr]) -> Result<(), String> {
    let output = Command::new("pkexec")
        .args(arguments)
        .output()
        .map_err(|error| format!("pkexec: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    Err(format!("pkexec: {}", error.trim()))
}

/// Only asks for a password when the installed program is not this one.
fn install_program(copy: &Path, bytes: &[u8], target: &Path) -> Result<(), String> {
    if std::fs::read(target).is_ok_and(|installed| installed == bytes) {
        return Ok(());
    }
    as_administrator(&[
        "/usr/bin/install".as_ref(),
        "-m755".as_ref(),
        copy.as_ref(),
        target.as_ref(),
    ])
}

/// Deletes the program installed for xfce4-screensaver.
pub fn remove_program() -> Result<(), String> {
    match system_program().filter(|program| program.exists()) {
        Some(program) => {
            as_administrator(&["/usr/bin/rm".as_ref(), "-f".as_ref(), program.as_ref()])
        }
        None => Ok(()),
    }
}

fn launcher(name: &str, command: &str) -> String {
    // Hidden from the applications menu, like those of xfce4-screensaver.
    format!(
        "[Desktop Entry]\nType=Application\nName={TITLE}{name}\nExec={command}\n\
         StartupNotify=false\nTerminal=false\nCategories=Screensaver;\n\
         OnlyShowIn=XFCE;\nHidden=true\n"
    )
}

/// Installs the screen savers of the library, and selects the one of a theme.
pub fn apply(theme: &Path, name: &str, sounds: bool) -> Result<(), String> {
    let text = |error: io::Error| error.to_string();
    let mut savers: Vec<Saver> = library::directory()
        .map(|directory| library::scan(&directory))
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.path != theme)
        .filter_map(|entry| {
            Some(Saver {
                program: parse::screen_saver(&entry.path)?,
                slug: slug(&entry.name),
                name: entry.name,
            })
        })
        .collect();
    let selected = slug(name);
    savers.retain(|saver| saver.slug != selected);
    savers.insert(
        0,
        Saver {
            name: name.to_owned(),
            slug: selected.clone(),
            program: parse::screen_saver(theme).ok_or("no screen saver")?,
        },
    );

    let data = data_directory().map_err(text)?;
    let folder = data.join(FOLDER);
    let launchers = launchers().map_err(text)?;
    let source = std::env::current_exe()
        .map_err(text)?
        .with_file_name(PROGRAM);
    let program = data.join(PROGRAM);
    let program_text = plain(&program).map_err(text)?;
    let bytes = std::fs::read(&source).map_err(|error| format!("{}: {error}", source.display()))?;

    let system = system_program();
    let xscreensaver = uses_xscreensaver();
    if system.is_none() && !xscreensaver {
        return Err("neither xfce4-screensaver nor XScreenSaver was found".to_owned());
    }
    std::fs::create_dir_all(&data).map_err(text)?;
    write(&program, &bytes, 0o755).map_err(text)?;
    // Before any change: the password may be refused.
    if let Some(system) = &system {
        install_program(&program, &bytes, system)?;
    }
    remove_files(&launchers, &data).map_err(text)?;
    std::fs::create_dir_all(&folder).map_err(text)?;
    std::fs::create_dir_all(&launchers).map_err(text)?;
    let mut commands = Vec::new();
    let sound = if sounds { SOUND } else { "" };
    for Saver {
        name,
        slug,
        program,
    } in &savers
    {
        let (extension, option) = format(program.kind);
        let file = folder.join(format!("{slug}.{extension}"));
        if matches!(program.kind, Kind::Slides | Kind::Shapes) {
            std::fs::create_dir_all(&file).map_err(text)?;
            for (index, content) in program.files.iter().enumerate() {
                let path = file.join(format!("{index:03}.picture"));
                write(&path, content, 0o644).map_err(text)?;
            }
        } else if let [content] = program.files.as_slice() {
            write(&file, content, 0o644).map_err(text)?;
        }
        let file = plain(&file).map_err(text)?;
        if let Some(system) = &system {
            let command = format!(
                "{} -root {sound}{option}\"{file}\"",
                plain(system).map_err(text)?
            );
            let path = launchers.join(format!("{PREFIX}{slug}.desktop"));
            write(&path, launcher(name, &command).as_bytes(), 0o644).map_err(text)?;
        }
        // The name comes first, between quotes.
        let title = name.replace(['"', '\\'], "").replace(char::is_control, " ");
        commands.push(format!(
            "\"{TITLE}{title}\" \"{program_text}\" -root {sound}{option}\"{file}\""
        ));
    }

    if system.is_some() {
        let id = format!("{MENU_PREFIX}{PREFIX}{selected}");
        settings::set_list(LIST, "string", &[&id])?;
        settings::set(MODE, "int", &[SINGLE])?;
    }
    if xscreensaver {
        let path = home().map_err(text)?.join(OTHER_SETTINGS);
        let current = read_if_exists(&path).map_err(text)?.unwrap_or_default();
        let defaults = OTHER_DEFAULTS
            .iter()
            .find_map(|path| std::fs::read(path).ok())
            .unwrap_or_default();
        let new = xscreensaver_settings(
            &String::from_utf8_lossy(&current),
            &String::from_utf8_lossy(&defaults),
            &commands,
            program_text,
        );
        write(&path, new.as_bytes(), 0o644).map_err(text)?;
    }
    Ok(())
}

fn read_if_exists(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether the daemon of XScreenSaver runs for this user.
fn uses_xscreensaver() -> bool {
    let owner = |path: &Path| Some(std::fs::metadata(path).ok()?.uid());
    let me = owner(Path::new("/proc/self"));
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .map(|process| process.path())
        .any(|process| {
            std::fs::read(process.join("comm")).is_ok_and(|name| name == b"xscreensaver\n")
                && owner(&process) == me
        })
}

/// Saves the settings of XScreenSaver before their first change. Returns the
/// command that puts them back. `script` is the one that already does so.
pub fn save_xscreensaver(data: &Path, script: &str) -> io::Result<Option<String>> {
    if script.contains(OTHER_SETTINGS) || !uses_xscreensaver() {
        return Ok(None);
    }
    let path = home()?.join(OTHER_SETTINGS);
    let target = settings::quote(&path.to_string_lossy());
    Ok(Some(match read_if_exists(&path)? {
        None => format!("rm -f {target}"),
        Some(bytes) => {
            let copy = data.join(OTHER_COPY);
            write(&copy, &bytes, 0o600)?;
            format!("cp {} {target}", settings::quote(&copy.to_string_lossy()))
        }
    }))
}

/// The lines of a setting: those that end with a backslash go on.
fn entries(text: &str) -> Vec<Vec<&str>> {
    let mut entries: Vec<Vec<&str>> = Vec::new();
    let mut goes_on = false;
    for line in text.lines() {
        match entries.last_mut() {
            Some(entry) if goes_on => entry.push(line),
            _ => entries.push(vec![line]),
        }
        goes_on = line.ends_with('\\');
    }
    entries
}

fn is_setting(entry: &[&str], name: &str) -> bool {
    entry[0]
        .split_once(':')
        .is_some_and(|(key, _)| key.trim().trim_start_matches('*') == name)
}

/// Adds our commands in front of the list of programs, and selects the first.
/// This list replaces the default one, which is then copied.
fn xscreensaver_settings(
    current: &str,
    defaults: &str,
    commands: &[String],
    program: &str,
) -> String {
    let current = entries(current);
    let default = entries(defaults);
    let programs = current
        .iter()
        .chain(&default)
        .find(|entry| is_setting(entry, "programs"));
    let mut text = String::new();
    for entry in &current {
        if !["mode", "selected", "programs"]
            .iter()
            .any(|name| is_setting(entry, name))
        {
            text += &(entry.join("\n") + "\n");
        }
    }
    text += "mode:\t\tone\nselected:\t0\nprograms:\t\\\n";
    for command in commands {
        text += &format!("\t{command}\t\\n\\\n");
    }
    for line in programs.iter().flat_map(|entry| &entry[1..]) {
        if !line.contains(program) {
            text += &format!("{line}\n");
        }
    }
    // Ends the last line that goes on.
    text + "\n"
}

/// Whether our screen savers were installed with their sounds.
pub fn have_sounds() -> bool {
    let launchers = launchers()
        .and_then(std::fs::read_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path());
    let settings = home().map(|home| home.join(OTHER_SETTINGS));
    launchers
        .chain(settings)
        .filter_map(|path| std::fs::read(path).ok())
        .any(|text| plays_sounds(&String::from_utf8_lossy(&text)))
}

fn plays_sounds(text: &str) -> bool {
    let option = format!(" -root {SOUND}");
    text.lines()
        .any(|line| line.contains(PROGRAM) && line.contains(&option))
}

/// Whether the list of xfce4-screensaver refers to our launchers.
pub fn is_selected() -> bool {
    settings::get(LIST).is_some_and(|list| list.contains(&format!("{MENU_PREFIX}{PREFIX}")))
}

/// Deletes our launchers and copies.
pub fn remove() -> io::Result<()> {
    remove_from(&launchers()?, &data_directory()?)
}

/// Deletes our copy of the settings of XScreenSaver.
pub fn remove_saved(data: &Path) -> io::Result<()> {
    ignore_missing(std::fs::remove_file(data.join(OTHER_COPY)))
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    result.or_else(|error| match error.kind() {
        io::ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    })
}

fn remove_from(launchers: &Path, data: &Path) -> io::Result<()> {
    remove_files(launchers, data)?;
    ignore_missing(std::fs::remove_file(data.join(PROGRAM)))
}

/// Deletes the launchers and the files they play.
fn remove_files(launchers: &Path, data: &Path) -> io::Result<()> {
    if let Ok(files) = std::fs::read_dir(launchers) {
        for file in files.flatten() {
            let name = file.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(PREFIX) && name.ends_with(".desktop") {
                ignore_missing(std::fs::remove_file(file.path()))?;
            }
        }
        // Unless it holds something else.
        let _ = std::fs::remove_dir(launchers);
    }
    remove_copies(&data.join(FOLDER))
}

/// Deletes the files that screen savers play, and their folder unless it holds
/// something else.
fn remove_copies(folder: &Path) -> io::Result<()> {
    if let Ok(files) = std::fs::read_dir(folder) {
        for file in files.flatten() {
            let path = file.path();
            match path.extension().and_then(OsStr::to_str) {
                Some("dll" | "picture" | "original") => ignore_missing(std::fs::remove_file(path))?,
                Some(SLIDES | SHAPES) if file.file_type()?.is_dir() => remove_copies(&path)?,
                _ => {}
            }
        }
        let _ = std::fs::remove_dir(folder);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULTS: &str = "! comment\n*mode: random\n*programs:\t\\\n  maze --root\t\\n\\\n  \
                            GL: helix --root \\n\\\n\n*lock: False\n";

    #[test]
    fn slugs_are_file_names() {
        assert_eq!(slug("The 60's USA (256 color)"), "the-60-s-usa-256-color");
    }

    #[test]
    fn xscreensaver_keeps_its_programs_and_settings() {
        let ours = ["\"/d/saver\" -root \"/d/a.dll\"".to_owned()];
        let first =
            xscreensaver_settings("timeout: 5\nmode:\tblank\n", DEFAULTS, &ours, "/d/saver");
        assert_eq!(
            first,
            "timeout: 5\nmode:\t\tone\nselected:\t0\nprograms:\t\\\n\
             \t\"/d/saver\" -root \"/d/a.dll\"\t\\n\\\n  maze --root\t\\n\\\n  \
             GL: helix --root \\n\\\n\n\n"
        );
        let again = xscreensaver_settings(&first, "", &ours, "/d/saver");
        assert_eq!(again.matches("/d/saver").count(), 1);
        assert_eq!(again.matches("maze --root").count(), 1);
        assert!(again.contains("timeout: 5"));
    }

    #[test]
    fn sounds_are_known_from_the_commands() {
        let launcher = |option| launcher("A", &format!("/d/xfce-plus-saver -root {option}\"/f\""));
        assert!(plays_sounds(&launcher(SOUND)));
        assert!(!plays_sounds(&launcher("")));
        assert!(!plays_sounds("  other -root --sound x"));
    }

    #[test]
    fn only_our_files_are_removed() {
        let root = std::env::temp_dir().join(format!("xfce-plus-savers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (launchers, data) = (root.join("launchers"), root.join("data"));
        let files = [
            "launchers/xfce-plus-a.desktop",
            "launchers/mine.desktop",
            "data/xfce-plus-saver",
            "data/screen-savers/a.dll",
            "data/screen-savers/b.picture",
            "data/screen-savers/c.slides/000.picture",
            "data/screen-savers/d.original",
            "data/screen-savers/e.shapes/000.picture",
            "data/wallpaper-1.jpg",
        ];
        for file in files {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), b"").unwrap();
        }
        remove_from(&launchers, &data).unwrap();
        remove_from(&root.join("missing"), &root.join("missing")).unwrap();
        let kept: Vec<_> = files
            .into_iter()
            .filter(|file| root.join(file).exists())
            .collect();
        let folder = data.join(FOLDER).exists();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(kept, ["launchers/mine.desktop", "data/wallpaper-1.jpg"]);
        assert!(!folder);
    }
}
