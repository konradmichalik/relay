//! The frontend's message catalog, reused for native menu labels so both share one source.

use std::collections::HashMap;

use crate::settings::Language;

const EN: &str = include_str!("../../src/lib/i18n/en.json");
const DE: &str = include_str!("../../src/lib/i18n/de.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    En,
    De,
}

/// The same rule as `pickLocale` in `src/lib/i18n/index.ts`: the first preferred language relay ships wins.
pub fn pick_locale<I, S>(preferred: I) -> Locale
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    preferred
        .into_iter()
        .find_map(|tag| {
            let language = tag.as_ref().split(['-', '_']).next()?.to_ascii_lowercase();
            match language.as_str() {
                "de" => Some(Locale::De),
                "en" => Some(Locale::En),
                _ => None,
            }
        })
        .unwrap_or(Locale::En)
}

pub struct Catalog(HashMap<String, String>);

impl Catalog {
    /// The language chosen in Settings › General, or the system's when none is chosen.
    pub fn for_language(language: Language) -> Self {
        Self::for_locale(match language {
            Language::System => pick_locale(sys_locale::get_locales()),
            Language::En => Locale::En,
            Language::De => Locale::De,
        })
    }

    fn for_locale(locale: Locale) -> Self {
        let source = match locale {
            Locale::En => EN,
            Locale::De => DE,
        };
        // Both files are embedded at compile time and checked by the tests below.
        Self(
            serde_json::from_str(source).expect("message catalog is a flat JSON object of strings"),
        )
    }

    /// Falls back to the key, so a missing message shows up in the UI instead of crashing it.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.0.get(key).map_or(key, String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_first_supported_language() {
        assert_eq!(pick_locale(["fr-FR", "de-AT", "en-US"]), Locale::De);
        assert_eq!(pick_locale(["en_GB"]), Locale::En);
        assert_eq!(pick_locale(["fr-FR"]), Locale::En);
        assert_eq!(pick_locale(Vec::<String>::new()), Locale::En);
    }

    #[test]
    fn both_catalogs_parse_and_translate() {
        let en = Catalog::for_locale(Locale::En);
        let de = Catalog::for_locale(Locale::De);
        assert_eq!(en.get("menu.file"), "File");
        assert_eq!(de.get("menu.file"), "Ablage");
        assert_eq!(de.get("menu.unknown"), "menu.unknown");
    }

    #[test]
    fn a_chosen_language_overrides_the_system() {
        assert_eq!(
            Catalog::for_language(Language::De).get("menu.file"),
            "Ablage"
        );
        assert_eq!(Catalog::for_language(Language::En).get("menu.file"), "File");
    }
}
