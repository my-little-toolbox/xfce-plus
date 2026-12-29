//! Where the files of a theme come from: a `.themepack` archive, which is a
//! CAB file, or a folder with a `.theme` file.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use cab::Cabinet;

/// No legitimate file of a theme comes close to this size.
const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024;
/// Themes have one level of folders at most.
const MAX_DEPTH: usize = 3;

enum Container {
    Pack(Cabinet<BufReader<File>>),
    Folder(PathBuf),
}

pub struct Source {
    container: Container,
    /// Names relative to the theme, as stored.
    entries: Vec<String>,
    /// The `.theme` file.
    main: String,
}

fn not_found(file: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("{file} is missing"))
}

/// Windows ignores case and separates folders with backslashes.
fn normalize(name: &str) -> String {
    name.replace('\\', "/").to_lowercase()
}

impl Source {
    /// Opens a `.themepack` file, or a `.theme` file and its folder.
    pub fn open(path: &Path) -> io::Result<Self> {
        let is_theme = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("theme"));
        if is_theme {
            let folder = path.parent().unwrap_or(Path::new("")).to_owned();
            let mut entries = Vec::new();
            list(&folder, "", MAX_DEPTH, &mut entries)?;
            let main = path.file_name().unwrap_or_default().to_string_lossy();
            return Ok(Self {
                container: Container::Folder(folder),
                entries,
                main: main.into_owned(),
            });
        }
        let cabinet = Cabinet::new(BufReader::new(File::open(path)?))?;
        let entries: Vec<String> = cabinet
            .folder_entries()
            .flat_map(|folder| folder.file_entries())
            .map(|file| file.name().to_owned())
            .collect();
        let main = entries
            .iter()
            .find(|name| normalize(name).ends_with(".theme"))
            .ok_or_else(|| not_found("*.theme"))?
            .clone();
        Ok(Self {
            container: Container::Pack(cabinet),
            entries,
            main,
        })
    }

    pub fn is_folder(&self) -> bool {
        matches!(self.container, Container::Folder(_))
    }

    pub fn read_theme(&mut self) -> io::Result<Vec<u8>> {
        self.read(&self.main.clone())
    }

    /// Reads a file of the theme. Only listed files can be read, so a name
    /// cannot escape from the theme.
    pub fn read(&mut self, file: &str) -> io::Result<Vec<u8>> {
        let wanted = normalize(file);
        let name = self
            .entries
            .iter()
            .find(|name| normalize(name) == wanted)
            .ok_or_else(|| not_found(file))?;
        let mut bytes = Vec::new();
        match &mut self.container {
            Container::Pack(cabinet) => cabinet
                .read_file(name)?
                .take(MAX_FILE_SIZE + 1)
                .read_to_end(&mut bytes)?,
            Container::Folder(folder) => File::open(folder.join(name))?
                .take(MAX_FILE_SIZE + 1)
                .read_to_end(&mut bytes)?,
        };
        if bytes.len() as u64 > MAX_FILE_SIZE {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "file too large"));
        }
        Ok(bytes)
    }
}

/// Lists regular files, without following symbolic links.
fn list(folder: &Path, prefix: &str, depth: usize, entries: &mut Vec<String>) -> io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type()?;
        if kind.is_file() {
            entries.push(name);
        } else if kind.is_dir() && depth > 1 {
            list(&entry.path(), &format!("{name}/"), depth - 1, entries)?;
        }
    }
    Ok(())
}
