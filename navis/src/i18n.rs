//! Translations of the panel's texts, the way Laravel Rust's coming `lang` module does them: the
//! English text is the key, and each language is a JSON file that maps it to the translation.
//!
//! ```json
//! { "Saved": "Збережено", "Showing :first to :last of :total results": "Показано з :first по :last з :total" }
//! ```
//!
//! Text without a translation reads as it is written, in English. Placeholders start with a colon
//! (`:name`; `:Name` capitalizes the value, `:NAME` writes it in capitals), and a text that
//! depends on a count lists its forms between bars, as Laravel's `trans_choice` does:
//! `"Вибрано :count запис|Вибрано :count записи|Вибрано :count записів"`. Templates call
//! `__("Saved")` and `trans_choice("1 record selected|:count records selected", count)`.
//!
//! The panel's own Ukrainian is built in; an application adds its texts, and words any of the
//! panel's differently, with [`Panel::translations`](crate::Panel::translations). When the
//! framework ships its own translations, this module gives way to them.

use std::collections::HashMap;
use std::sync::Arc;

use laravel::view::minijinja::Error;
use laravel::view::minijinja::value::{Kwargs, Value};

/// The languages built into the crate, by code. English needs no file: it is the keys.
const BUILT_IN: &[(&str, &str)] = &[("uk", include_str!("../lang/uk.json"))];

/// The language texts are written in.
pub const FALLBACK: &str = "en";

/// The panel's languages and their texts.
pub struct I18n {
    default: String,
    available: Vec<String>,
    /// For each language, its translations: the panel's, with the application's laid over them.
    texts: HashMap<String, HashMap<String, String>>,
}

impl I18n {
    /// The panel's `default` language and the `enabled` others, with the application's `extra`
    /// translations (language code, JSON) laid over the built-in ones.
    ///
    /// # Errors
    ///
    /// When a language code isn't one, or a source isn't a JSON object of texts.
    pub fn new(default: &str, enabled: &[String], extra: &[(String, String)]) -> Result<Self, String> {
        let default = language_code(default)?;
        let mut available = vec![default.clone()];
        for code in enabled {
            let code = language_code(code)?;
            if !available.contains(&code) {
                available.push(code);
            }
        }
        let mut texts: HashMap<String, HashMap<String, String>> = HashMap::new();
        let sources = BUILT_IN.iter().map(|(code, source)| ((*code).to_owned(), *source));
        let extra = extra.iter().map(|(code, source)| (code.clone(), source.as_str()));
        for (code, source) in sources.chain(extra) {
            let code = language_code(&code)?;
            let parsed: HashMap<String, String> = serde_json::from_str(source)
                .map_err(|error| format!("the `{code}` translations aren't a JSON object of texts: {error}"))?;
            texts.entry(code).or_default().extend(parsed);
        }
        Ok(Self {
            default,
            available,
            texts,
        })
    }

    /// The panel's languages: each code with the language's own name for itself, in the order
    /// they were enabled.
    pub fn languages(&self) -> Vec<(String, String)> {
        self.available
            .iter()
            .map(|code| (code.clone(), autonym(code)))
            .collect()
    }

    /// The enabled language `code` names, if it is one.
    pub fn enabled(&self, code: &str) -> Option<String> {
        self.available
            .iter()
            .find(|own| own.eq_ignore_ascii_case(code))
            .cloned()
    }

    /// The language for a request: the one its `Accept-Language` header prefers most among the
    /// enabled ones (`uk-UA` gets `uk`), else the default.
    pub fn pick(&self, accept_language: Option<&str>) -> String {
        let mut wanted: Vec<(f32, &str)> = accept_language
            .unwrap_or_default()
            .split(',')
            .filter_map(|part| {
                let mut pieces = part.split(';');
                let tag = pieces.next()?.trim();
                let weight = pieces
                    .find_map(|piece| piece.trim().strip_prefix("q="))
                    .and_then(|q| q.parse().ok())
                    .unwrap_or(1.0);
                (!tag.is_empty() && weight > 0.0).then_some((weight, tag))
            })
            .collect();
        wanted.sort_by(|a, b| b.0.total_cmp(&a.0));
        wanted
            .iter()
            .find_map(|(_, tag)| self.enabled(tag).or_else(|| self.enabled(base(tag))))
            .unwrap_or_else(|| self.default.clone())
    }

    /// `text` in `lang`, with its placeholders filled in from `args`. A text no file translates
    /// reads as written.
    pub fn get(&self, lang: &str, text: &str, args: &[(&str, String)]) -> String {
        fill(self.translated(lang, text), args)
    }

    /// The form of `text` for `count` in `lang`, with `:count` and the other placeholders filled
    /// in. The forms are separated by bars, as many as the language has: two in English (one,
    /// other), three in Ukrainian (one, few, many).
    pub fn choice(&self, lang: &str, text: &str, count: i64, args: &[(&str, String)]) -> String {
        let translated = self.translated(lang, text);
        let forms: Vec<&str> = translated.split('|').collect();
        // The forms are the language's they come from: English when nothing translated them.
        let rules = if translated == text { FALLBACK } else { lang };
        let form = forms[plural_index(rules, count).min(forms.len() - 1)];
        let mut all = vec![("count", count.to_string())];
        all.extend(args.iter().map(|(name, value)| (*name, value.clone())));
        fill(form, &all)
    }

    /// `text` as `lang`, its language without a region and then the default translate it.
    fn translated<'a>(&'a self, lang: &str, text: &'a str) -> &'a str {
        [lang, base(lang), self.default.as_str()]
            .iter()
            .find_map(|code| self.texts.get(*code)?.get(text))
            .map_or(text, String::as_str)
    }
}

/// A language code as the panel writes it: `uk`, `pt_BR`.
fn language_code(code: &str) -> Result<String, String> {
    let code = code.trim().replace('-', "_");
    let valid = !code.is_empty()
        && code.len() <= 12
        && code
            .split('_')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()));
    if valid {
        Ok(code)
    } else {
        Err(format!("`{code}` is not a language code"))
    }
}

/// A language without its region: `pt` for `pt_BR` or `pt-BR`.
fn base(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

/// `text` with `:name`, `:Name` and `:NAME` replaced by the values in `args`.
fn fill(text: &str, args: &[(&str, String)]) -> String {
    let mut args: Vec<&(&str, String)> = args.iter().collect();
    // `:counter` before `:count`.
    args.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    let mut out = text.to_owned();
    for (name, value) in args {
        let mut capital = String::new();
        let mut chars = value.chars();
        if let Some(first) = chars.next() {
            capital.extend(first.to_uppercase());
            capital.push_str(chars.as_str());
        }
        let upper_name = name.to_uppercase();
        let mut title_name = (*name).to_owned();
        if let Some(first) = title_name.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        out = out
            .replace(&format!(":{upper_name}"), &value.to_uppercase())
            .replace(&format!(":{title_name}"), &capital)
            .replace(&format!(":{name}"), value);
    }
    out
}

/// Which of a text's forms a count takes in a language, by the rules Laravel's `trans_choice`
/// follows.
fn plural_index(lang: &str, count: i64) -> usize {
    let n = count.unsigned_abs();
    match base(lang) {
        "uk" | "ru" | "be" | "bs" | "hr" | "sr" => {
            if n % 10 == 1 && n % 100 != 11 {
                0
            } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
                1
            } else {
                2
            }
        }
        "pl" => {
            if n == 1 {
                0
            } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
                1
            } else {
                2
            }
        }
        "cs" | "sk" => match n {
            1 => 0,
            2..=4 => 1,
            _ => 2,
        },
        "fr" | "pt" if lang != "pt" => usize::from(n > 1),
        "ja" | "ko" | "zh" | "tr" | "th" | "vi" | "id" | "ka" => 0,
        _ => usize::from(n != 1),
    }
}

/// A language's name for itself, as the language menu shows it.
fn autonym(code: &str) -> String {
    let name = match base(code) {
        "en" => "English",
        "uk" => "Українська",
        "de" => "Deutsch",
        "fr" => "Français",
        "es" => "Español",
        "it" => "Italiano",
        "pl" => "Polski",
        "pt" => "Português",
        "nl" => "Nederlands",
        "cs" => "Čeština",
        "ja" => "日本語",
        "zh" => "中文",
        "ar" => "العربية",
        "he" => "עברית",
        "tr" => "Türkçe",
        _ => return code.to_uppercase(),
    };
    name.to_owned()
}

/// Who reads a page: their language and the clock times are shown by.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    pub i18n: &'a I18n,
    pub lang: &'a str,
    pub zone: &'a laravel::time::tz::TimeZone,
}

impl<'a> Reader<'a> {
    /// What the application calls columns, fields and their values.
    pub(crate) const fn names(self) -> Names<'a> {
        Names {
            i18n: self.i18n,
            lang: self.lang,
        }
    }
}

/// What the application calls a resource's columns, fields and values in the reader's language:
/// a label given in code, else the name in words (`price_cents` reads "Price cents"), translated
/// like any other text. The same words translate a field's name in a validation message.
pub(crate) struct Names<'a> {
    pub i18n: &'a I18n,
    pub lang: &'a str,
}

impl Names<'_> {
    /// A column's or a field's label.
    pub(crate) fn field(&self, name: &str, given: Option<&str>) -> String {
        let text = given.map_or_else(|| crate::resource::words(name), str::to_owned);
        self.i18n.get(self.lang, &text, &[])
    }

    /// How one of a column's values reads, from its English wording.
    pub(crate) fn value(&self, wording: impl FnOnce() -> String) -> String {
        self.i18n.get(self.lang, &wording(), &[])
    }

    /// Text given in code, such as a section's heading or a field's help.
    pub(crate) fn text(&self, text: &str) -> String {
        self.i18n.get(self.lang, text, &[])
    }
}

/// Where a request keeps its language for the templates it renders.
pub(crate) const REQUEST_LANGUAGE: &str = "navis.language";

/// The language of the request being answered, which templates use when they name none.
fn request_language() -> String {
    laravel::context::get_hidden(REQUEST_LANGUAGE).unwrap_or_else(|| FALLBACK.to_owned())
}

/// A template's named arguments as placeholder values, leaving out `lang`, and `count` when it
/// picks a form.
fn placeholders(kwargs: &Kwargs, counting: bool) -> Result<Vec<(String, String)>, Error> {
    let mut args = Vec::new();
    for name in kwargs.args() {
        if name == "lang" || (counting && name == "count") {
            continue;
        }
        let value: Value = kwargs.get(name)?;
        let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        args.push((name.to_owned(), text));
    }
    Ok(args)
}

/// `__("Saved")` in templates, with placeholder values as named arguments:
/// `__("Delete “:title”?", title=record.title)`. `lang=` picks a language other than the request's.
pub(crate) fn get_function(i18n: &Arc<I18n>, text: &str, kwargs: &Kwargs) -> Result<String, Error> {
    let lang: Option<String> = kwargs.get("lang")?;
    let args = placeholders(kwargs, false)?;
    kwargs.assert_all_used()?;
    let borrowed: Vec<(&str, String)> = args
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    Ok(i18n.get(&lang.unwrap_or_else(request_language), text, &borrowed))
}

/// `trans_choice("1 record selected|:count records selected", count)` in templates.
pub(crate) fn choice_function(
    i18n: &Arc<I18n>,
    text: &str,
    count: Option<i64>,
    kwargs: &Kwargs,
) -> Result<String, Error> {
    let lang: Option<String> = kwargs.get("lang")?;
    let named: Option<i64> = kwargs.get("count")?;
    let args = placeholders(kwargs, true)?;
    kwargs.assert_all_used()?;
    let borrowed: Vec<(&str, String)> = args
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    let count = count.or(named).unwrap_or_default();
    Ok(i18n.choice(&lang.unwrap_or_else(request_language), text, count, &borrowed))
}

/// Whether `lang` is written right to left: Arabic, Hebrew, Persian, Urdu and the
/// Kurdish and other languages written in their scripts.
pub fn is_rtl(lang: &str) -> bool {
    let base = lang.split(['-', '_']).next().unwrap_or(lang).to_ascii_lowercase();
    matches!(
        base.as_str(),
        "ar" | "he" | "fa" | "ur" | "ckb" | "ku" | "ps" | "sd" | "yi" | "dv" | "ug"
    )
}

#[cfg(test)]
mod tests {
    use super::{BUILT_IN, I18n, fill, plural_index};

    fn ukrainian() -> I18n {
        I18n::new("en", &["uk".to_owned()], &[]).unwrap()
    }

    #[test]
    fn english_is_the_key_and_reads_as_written() {
        let i18n = ukrainian();
        assert_eq!(i18n.get("uk", "Saved", &[]), "Збережено");
        assert_eq!(i18n.get("en", "Saved", &[]), "Saved");
        assert_eq!(i18n.get("uk", "Nothing like this", &[]), "Nothing like this");
        assert_eq!(
            i18n.get("uk_UA", "Saved", &[]),
            "Збережено",
            "a region falls back to its language"
        );
    }

    #[test]
    fn the_application_adds_and_rewords() {
        let extra = vec![("uk".to_owned(), r#"{ "Price": "Ціна", "Saved": "Готово" }"#.to_owned())];
        let i18n = I18n::new("en", &["uk".to_owned()], &extra).unwrap();
        assert_eq!(i18n.get("uk", "Price", &[]), "Ціна");
        assert_eq!(i18n.get("uk", "Saved", &[]), "Готово");
    }

    #[test]
    fn placeholders_are_filled_and_capitalized() {
        let args = [("name", "taylor".to_owned()), ("names", "all".to_owned())];
        assert_eq!(fill(":Name and :names, :NAME", &args), "Taylor and all, TAYLOR");
    }

    #[test]
    fn counts_pick_each_language_s_form() {
        let i18n = ukrainian();
        let selected = |lang, count| i18n.choice(lang, "1 record selected|:count records selected", count, &[]);
        assert_eq!(selected("en", 1), "1 record selected");
        assert_eq!(selected("en", 5), "5 records selected");
        assert_eq!(selected("uk", 1), "Вибрано 1 запис");
        assert_eq!(selected("uk", 3), "Вибрано 3 записи");
        assert_eq!(selected("uk", 11), "Вибрано 11 записів");
        assert_eq!(selected("uk", 21), "Вибрано 21 запис");
        // Text no file translates keeps English's forms.
        assert_eq!(i18n.choice("uk", "one apple|:count apples", 3, &[]), "3 apples");
        assert_eq!(plural_index("pl", 22), 1);
        assert_eq!(plural_index("ja", 5), 0);
    }

    #[test]
    fn the_browser_language_is_picked_among_the_enabled_ones() {
        let i18n = ukrainian();
        assert_eq!(i18n.pick(Some("uk-UA,uk;q=0.9,en;q=0.8")), "uk");
        assert_eq!(i18n.pick(Some("de-DE,de;q=0.9,uk;q=0.5")), "uk");
        assert_eq!(i18n.pick(Some("de-DE,de;q=0.9")), "en");
        assert_eq!(i18n.pick(None), "en");
        assert_eq!(I18n::new("uk", &[], &[]).unwrap().pick(Some("en")), "uk");
    }

    #[test]
    fn languages_name_themselves() {
        assert_eq!(
            ukrainian().languages(),
            vec![
                ("en".to_owned(), "English".to_owned()),
                ("uk".to_owned(), "Українська".to_owned())
            ]
        );
    }

    #[test]
    fn bad_sources_are_reported() {
        assert!(I18n::new("not a language!", &[], &[]).is_err());
        assert!(I18n::new("en", &[], &[("uk".to_owned(), "[1, 2]".to_owned())]).is_err());
    }

    /// Every text the panel shows is translated into every built-in language.
    #[test]
    fn built_in_translations_are_whole() {
        let english_texts = english_texts();
        for (code, source) in BUILT_IN {
            let texts: std::collections::HashMap<String, String> = serde_json::from_str(source).unwrap();
            let missing: Vec<&String> = english_texts.iter().filter(|text| !texts.contains_key(*text)).collect();
            assert!(missing.is_empty(), "`{code}` lacks {missing:?}");
            // A translation may leave a placeholder out, but never names one English lacks:
            // that is a typo, and would show as written.
            for (english, translated) in &texts {
                let known = placeholder_names(english);
                for name in placeholder_names(translated) {
                    assert!(
                        known.contains(&name),
                        "`{code}`: {translated:?} has :{name}, which {english:?} lacks"
                    );
                }
            }
        }
    }

    /// The English texts the panel's templates and code show.
    fn english_texts() -> Vec<String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut found = Vec::new();
        let mut files = vec![root.join("resources/views"), root.join("src")];
        while let Some(path) = files.pop() {
            if path.is_dir() {
                files.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
                continue;
            }
            // This file's examples aren't texts the panel shows.
            if path.ends_with("i18n.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            // `__("…"` and `trans_choice("…"` in templates.
            for opener in ["__(\"", "trans_choice(\""] {
                for piece in source.split(opener).skip(1) {
                    if let Some(end) = piece.find('"') {
                        found.push(piece[..end].to_owned());
                    }
                }
            }
            // `i18n.get(lang, "…"` and `i18n.choice(lang, "…"` in code: the language comes first.
            for opener in [".get(", ".choice("] {
                for piece in source.split(opener).skip(1) {
                    let Some(at) = piece.find("lang,").filter(|at| *at < 40) else {
                        continue;
                    };
                    let Some(text) = piece[at + 5..].trim_start().strip_prefix('"') else {
                        continue;
                    };
                    if let Some(end) = text.find('"') {
                        found.push(text[..end].to_owned());
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    fn placeholder_names(text: &str) -> Vec<String> {
        text.split(':')
            .skip(1)
            .map(|rest| {
                rest.chars()
                    .take_while(char::is_ascii_alphabetic)
                    .collect::<String>()
                    .to_lowercase()
            })
            .filter(|name| !name.is_empty())
            .collect()
    }
}
