//! The languages a panel speaks.

use std::fmt;

/// A language of the panel: one of those built in, or an application's own with
/// [`Language::custom`].
///
/// ```
/// use navis::Language;
///
/// assert_eq!(Language::PtBr.code(), "pt_BR");
/// assert_eq!(Language::PtBr.tag(), "pt-BR");
/// assert_eq!(Language::PtBr.name(), "Português (Brasil)");
/// assert_eq!(Language::custom("pt-br"), Language::PtBr);
/// ```
///
/// A language has three spellings, and this type is the one place that knows them: its code,
/// as Laravel names translation files (`pt_BR`); its tag, as browsers, CLDR and `lang=""` read
/// it (`pt-BR`); and its name in itself, as the language switch shows it.
///
/// More languages will be built in, so a `match` on it needs a `_` arm.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Language {
    /// English, the language the panel's texts are written in.
    En,
    /// Ukrainian.
    Uk,
    /// German.
    De,
    /// Spanish.
    Es,
    /// French.
    Fr,
    /// Italian.
    It,
    /// Japanese.
    Ja,
    /// Dutch.
    Nl,
    /// Polish.
    Pl,
    /// Portuguese as written in Brazil.
    PtBr,
    /// Turkish.
    Tr,
    /// Chinese in simplified characters.
    ZhCn,
    /// An application's own language, with its code as written (`cs`, `pt_PT`). Make one with
    /// [`Language::custom`], which gives a built-in language for a built-in code.
    Custom(String),
}

/// The built-in languages: each with its code and its name in itself.
const BUILT_IN: [(Language, &str, &str); 12] = [
    (Language::En, "en", "English"),
    (Language::Uk, "uk", "Українська"),
    (Language::De, "de", "Deutsch"),
    (Language::Es, "es", "Español"),
    (Language::Fr, "fr", "Français"),
    (Language::It, "it", "Italiano"),
    (Language::Ja, "ja", "日本語"),
    (Language::Nl, "nl", "Nederlands"),
    (Language::Pl, "pl", "Polski"),
    (Language::PtBr, "pt_BR", "Português (Brasil)"),
    (Language::Tr, "tr", "Türkçe"),
    (Language::ZhCn, "zh_CN", "简体中文"),
];

impl Language {
    /// Every language built into the panel, English first.
    pub fn built_in() -> impl Iterator<Item = Self> {
        BUILT_IN.into_iter().map(|(language, _, _)| language)
    }

    /// The language a code or tag names: `pt_BR`, `pt-BR` and `pt-br` are all [`Language::PtBr`];
    /// a code no built-in language has is the application's own.
    pub fn custom(code: impl AsRef<str>) -> Self {
        let code = code.as_ref().trim().replace('-', "_");
        BUILT_IN
            .into_iter()
            .find(|(_, own, _)| own.eq_ignore_ascii_case(&code))
            .map_or(Self::Custom(code), |(language, _, _)| language)
    }

    /// The code translation files are named by: `uk`, `pt_BR`.
    pub fn code(&self) -> &str {
        match self {
            Self::Custom(code) => code,
            built_in => BUILT_IN
                .iter()
                .find(|(language, _, _)| language == built_in)
                .map_or("", |(_, code, _)| code),
        }
    }

    /// The tag browsers and CLDR read, for `lang=""`, number and date formats: `uk`, `pt-BR`.
    pub fn tag(&self) -> String {
        self.code().replace('_', "-")
    }

    /// The language's name for itself, as the language switch shows it. An application's own
    /// language is named by its code when the panel doesn't know its name.
    pub fn name(&self) -> String {
        if let Some((_, _, name)) = BUILT_IN.iter().find(|(language, _, _)| language == self) {
            return (*name).to_owned();
        }
        let code = self.code();
        let known = match code.split('_').next().unwrap_or(code).to_ascii_lowercase().as_str() {
            "cs" => "Čeština",
            "pt" => "Português",
            "zh" => "中文",
            "ar" => "العربية",
            "he" => "עברית",
            _ => return code.to_owned(),
        };
        known.to_owned()
    }

    /// Whether this is one of the languages built into the panel.
    pub const fn is_built_in(&self) -> bool {
        !matches!(self, Self::Custom(_))
    }

    /// Whether the code is one: letters and digits in parts joined by `_`, such as `pt_BR`.
    pub(crate) fn is_valid(&self) -> bool {
        let code = self.code();
        !code.is_empty()
            && code.len() <= 12
            && code
                .split('_')
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()))
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::Language;

    #[test]
    fn every_built_in_language_round_trips_its_code_and_tag() {
        for language in Language::built_in() {
            assert!(language.is_built_in());
            assert_eq!(Language::custom(language.code()), language);
            assert_eq!(Language::custom(language.tag()), language);
            assert_eq!(Language::custom(language.tag().to_lowercase()), language);
        }
        assert_eq!(Language::ZhCn.code(), "zh_CN");
        assert_eq!(Language::ZhCn.tag(), "zh-CN");
        assert_eq!(Language::ZhCn.name(), "简体中文");
        assert_eq!(Language::custom("pt_br"), Language::PtBr);
    }

    #[test]
    fn an_application_s_own_language_keeps_its_code() {
        let czech = Language::custom("cs");
        assert_eq!(czech, Language::Custom("cs".into()));
        assert!(!czech.is_built_in());
        assert_eq!(czech.name(), "Čeština");
        assert_eq!(Language::custom("pt-PT").tag(), "pt-PT");
        assert_eq!(Language::custom("pt-PT").code(), "pt_PT");
        assert_eq!(Language::custom("xx").name(), "xx");
        assert!(!Language::custom("not a language!").is_valid());
    }
}
