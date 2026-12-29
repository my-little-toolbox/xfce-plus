//! Interface strings: English by default, French on French systems.

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    French,
}

impl Language {
    /// Reads the message language from the environment, with gettext precedence.
    pub fn from_env() -> Self {
        Self::detect(|name| std::env::var(name).ok())
    }

    fn detect(var: impl Fn(&str) -> Option<String>) -> Self {
        let set = |name: &str| var(name).filter(|value| !value.is_empty());
        let locale = set("LC_ALL")
            .or_else(|| set("LC_MESSAGES"))
            .or_else(|| set("LANG"))
            .unwrap_or_default();
        // Like gettext, ignore LANGUAGE in the C locale.
        if locale.is_empty() || locale == "POSIX" || locale == "C" || locale.starts_with("C.") {
            return Self::English;
        }
        set("LANGUAGE")
            .unwrap_or(locale)
            .split(':')
            .find_map(Self::from_code)
            .unwrap_or(Self::English)
    }

    fn from_code(code: &str) -> Option<Self> {
        match code.split(['_', '.', '@']).next()? {
            "fr" => Some(Self::French),
            "en" => Some(Self::English),
            _ => None,
        }
    }
}

/// Every string of the interface. A missing or unknown key fails the tests.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strings {
    pub window_title: String,
    pub theme_label: String,
    pub current_settings: String,
    pub other_theme: String,
    pub save_as: String,
    pub delete: String,
    pub clean_up: String,
    pub preview_of: String,
    pub previews_group: String,
    pub screen_saver_button: String,
    pub pointers_sounds_button: String,
    pub settings_group: String,
    pub settings_help: Vec<String>,
    pub categories: [String; crate::app::CATEGORY_COUNT],
    pub screen_saver_sounds: String,
    pub rotate_monthly: String,
    pub ok: String,
    pub cancel: String,
    pub apply: String,
    pub close: String,
    pub my_computer: String,
    pub network_neighborhood: String,
    pub recycle_bin: String,
    pub my_documents: String,
    pub inactive_window: String,
    pub active_window: String,
    pub menu_normal: String,
    pub menu_disabled: String,
    pub menu_selected: String,
    pub window_text: String,
    pub message_box: String,
    pub message_text: String,
    pub details_title: String,
    pub tab_pointers: String,
    pub tab_sounds: String,
    pub tab_visuals: String,
    pub file_label: String,
    pub no_file: String,
    pub play: String,
    pub pointer_roles: [String; crate::theme::POINTER_ROLES.len()],
    pub sound_events: [String; crate::theme::SOUND_EVENTS.len()],
    pub visual_wallpaper: String,
    pub delete_unavailable: Vec<String>,
    pub nothing_to_apply: Vec<String>,
    pub clean_up_question: Vec<String>,
    pub clean_up_done: Vec<String>,
    pub clean_up_failed: String,
    pub apply_failed: String,
    pub register_failed: String,
    pub play_failed: String,
    pub save_unavailable: Vec<String>,
    pub open_unavailable: Vec<String>,
    pub load_failed: String,
    pub load_incomplete: String,
}

impl Strings {
    pub fn load(language: Language) -> Self {
        let source = match language {
            Language::English => include_str!("../assets/locales/en.toml"),
            Language::French => include_str!("../assets/locales/fr.toml"),
        };
        toml::from_str(source).expect("embedded locale files are checked by the tests")
    }

    /// Labels of the desktop icons, in `theme::DesktopIcon::ALL` order.
    pub fn icon_labels(&self) -> [&str; 4] {
        [
            &self.my_computer,
            &self.network_neighborhood,
            &self.recycle_bin,
            &self.my_documents,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect(vars: &[(&str, &str)]) -> Language {
        Language::detect(|name| {
            vars.iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        })
    }

    #[test]
    fn locales_are_complete() {
        Strings::load(Language::English);
        Strings::load(Language::French);
    }

    #[test]
    fn mnemonics_are_unique_in_the_main_window() {
        for language in [Language::English, Language::French] {
            let s = Strings::load(language);
            let mut labels = vec![
                &s.theme_label,
                &s.save_as,
                &s.delete,
                &s.clean_up,
                &s.screen_saver_button,
                &s.pointers_sounds_button,
                &s.screen_saver_sounds,
                &s.rotate_monthly,
                &s.apply,
            ];
            labels.extend(&s.categories);
            let mut seen = std::collections::HashSet::new();
            for label in labels {
                let at = label.find('&').expect("label has a mnemonic");
                let key = label[at + 1..].chars().next().unwrap();
                assert!(key.is_ascii_alphabetic(), "{label}: not a plain letter");
                assert!(seen.insert(key.to_ascii_lowercase()), "{label}: duplicate");
            }
        }
    }

    #[test]
    fn language_detection() {
        assert_eq!(detect(&[]), Language::English);
        assert_eq!(detect(&[("LANG", "fr_FR.UTF-8")]), Language::French);
        assert_eq!(detect(&[("LANG", "de_DE.UTF-8")]), Language::English);
        assert_eq!(
            detect(&[("LANG", "fr_FR.UTF-8"), ("LC_ALL", "C.UTF-8")]),
            Language::English
        );
        assert_eq!(
            detect(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "de:fr:en")]),
            Language::French
        );
    }
}
