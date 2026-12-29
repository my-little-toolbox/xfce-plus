//! Themes installed by the user, loaded in the background.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;

use crate::parse;
use crate::theme::Theme;

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
}

/// `$XDG_CONFIG_HOME/xfce-plus`, usually `~/.config/xfce-plus`.
pub fn directory() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(config.join("xfce-plus"))
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(wanted))
}

fn children(directory: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
}

/// Lists the `.themepack` files of a directory, and its folders that contain a
/// `.theme` file. A missing directory is empty.
pub fn scan(directory: &Path) -> Vec<Entry> {
    let mut entries: Vec<Entry> = children(directory)
        .flat_map(|path| -> Vec<PathBuf> {
            if path.is_dir() {
                children(&path)
                    .filter(|file| has_extension(file, "theme") && file.is_file())
                    .collect()
            } else if has_extension(&path, "themepack") {
                vec![path]
            } else {
                Vec::new()
            }
        })
        .filter_map(|path| {
            // The names inside the packs are often truncated.
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(Entry { name, path })
        })
        .collect();
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    entries
}

/// A theme being read by another thread.
pub struct Loading(Receiver<Result<Theme, String>>);

impl Loading {
    pub fn start(ctx: &egui::Context, entry: &Entry) -> Self {
        let (sender, receiver) = channel();
        let (ctx, name, path) = (ctx.clone(), entry.name.clone(), entry.path.clone());
        std::thread::spawn(move || {
            // Nobody listens anymore if another theme was picked meanwhile.
            let _ = sender.send(parse::load(&path, &name));
            ctx.request_repaint();
        });
        Self(receiver)
    }

    /// Returns the result once it is available.
    pub fn poll(&self) -> Option<Result<Theme, String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            // The thread panicked on a corrupt file.
            Err(TryRecvError::Disconnected) => Some(Err("corrupt file".to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_lists_packs_and_folders() {
        let dir = std::env::temp_dir().join(format!("xfce-plus-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder.themepack")).unwrap();
        for name in ["b.themepack", "A.ThemePack", "notes.txt"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        std::fs::write(dir.join("folder.themepack/C.Theme"), b"").unwrap();
        let names: Vec<_> = scan(&dir).into_iter().map(|entry| entry.name).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["A", "b", "C"]);
        assert!(scan(&dir).is_empty());
    }
}
