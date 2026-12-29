//! Tolerant reader for `.theme` files.

use std::collections::HashMap;

pub struct Ini {
    /// Lower case "section\nkey" to value.
    values: HashMap<String, String>,
}

fn lookup_key(section: &str, key: &str) -> String {
    format!("{}\n{}", section.to_lowercase(), key.to_lowercase())
}

/// Windows 95/98 themes spell some sections with their full registry path.
fn short_section(section: &str) -> &str {
    const CLASSES: &str = r"Software\Classes\";
    const CURRENT: &str = r"\.Current";
    if let Some((start, rest)) = section.split_at_checked(CLASSES.len())
        && start.eq_ignore_ascii_case(CLASSES)
    {
        return rest;
    }
    let end = section.len().saturating_sub(CURRENT.len());
    match section.split_at_checked(end) {
        Some((rest, end)) if end.eq_ignore_ascii_case(CURRENT) => rest,
        _ => section,
    }
}

impl Ini {
    /// Unknown sections are kept and malformed lines ignored. The text is
    /// CP1252 unless it starts with a Unicode byte order mark.
    pub fn parse(bytes: &[u8]) -> Self {
        let (text, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
        let mut values = HashMap::new();
        let mut section = "";
        for line in text.lines().map(str::trim) {
            if line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = short_section(name.trim());
            } else if let Some((key, value)) = line.split_once('=') {
                let value = value.trim().trim_matches('"').to_owned();
                values.insert(lookup_key(section, key.trim()), value);
            }
        }
        Self { values }
    }

    /// Value of a key, if present and not empty.
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.values
            .get(&lookup_key(section, key))
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    /// File shipped with the theme that a key refers to, with `/` separators.
    /// `None` for the files of Windows itself, which are not available.
    pub fn file(&self, section: &str, key: &str) -> Option<String> {
        let mut value = self.get(section, key)?;
        // Icons may end with a resource index: "file.ico,0".
        if let Some((file, index)) = value.rsplit_once(',')
            && index.trim().parse::<i32>().is_ok()
        {
            value = file;
        }
        value = value.trim_matches('"');
        if value.to_lowercase().starts_with("%themedir%") {
            value = &value["%themedir%".len()..];
        }
        // Themes ship no programs: these are the icons of Windows.
        let is_program = [".dll", ".exe"]
            .iter()
            .any(|extension| value.to_lowercase().ends_with(extension));
        if value.contains('%') || value.contains(':') || is_program {
            return None;
        }
        Some(value.replace('\\', "/").trim_start_matches('/').to_owned())
            .filter(|file| !file.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::Ini;

    #[test]
    fn values_and_files() {
        let ini = Ini::parse(
            b"; comment\r\nstray\r\n[Theme]\r\nDisplayName=Caf\xe9\r\n[A\\B]\r\n\
              one=%ThemeDir%Plus!\\x.ico,0\r\ntwo=%SystemRoot%\\y.dll,-123\r\n\
              three=dir\\z.cur\r\nempty=\r\nfour=C:\\w.cur\r\nfive=mydocs.dll,0\r\n\
              six=\"%ThemeDir%a b.scr\"\r\n",
        );
        assert_eq!(ini.get("theme", "displayname"), Some("Café"));
        assert_eq!(ini.get("theme", "nothing"), None);
        assert_eq!(ini.file("a\\b", "ONE").as_deref(), Some("Plus!/x.ico"));
        assert_eq!(ini.file("a\\b", "two"), None);
        assert_eq!(ini.file("a\\b", "three").as_deref(), Some("dir/z.cur"));
        assert_eq!(ini.file("a\\b", "empty"), None);
        assert_eq!(ini.file("a\\b", "four"), None);
        assert_eq!(ini.file("a\\b", "five"), None);
        assert_eq!(ini.file("a\\b", "six").as_deref(), Some("a b.scr"));
    }

    #[test]
    fn registry_paths_are_shortened() {
        let ini = Ini::parse(b"[Software\\Classes\\CLSID\\x]\na=1\n[Apps\\Open\\.current]\nb=2\n");
        assert_eq!(ini.get("CLSID\\x", "a"), Some("1"));
        assert_eq!(ini.get("Apps\\Open", "b"), Some("2"));
    }
}
