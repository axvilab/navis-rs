//! Translations of the panel's own texts, in [Fluent](https://projectfluent.org/).
//!
//! Each language is a `.ftl` file built into the crate. An app can replace any message
//! or add a language, and templates call `{{ t(key="auth-email", lang=lang) }}`, with any
//! other argument passed to the message: `t(key="...", lang=lang, name=user.name)`.

use std::collections::HashMap;
use std::sync::Arc;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_langneg::{NegotiationStrategy, negotiate_languages, parse_accepted_languages};
use laravel::view::minijinja::Error;
use laravel::view::minijinja::value::{Kwargs, Value};
use unic_langid::LanguageIdentifier;

/// The languages built into the crate, by code.
const BUILT_IN: &[(&str, &str)] = &[
    ("en", include_str!("../lang/en/navis.ftl")),
    ("uk", include_str!("../lang/uk/navis.ftl")),
];

/// The language every other one falls back to for missing messages.
pub const FALLBACK: &str = "en";

type Bundle = FluentBundle<FluentResource>;

/// The panel's languages: one bundle per language, each falling back to English.
pub struct I18n {
    default: LanguageIdentifier,
    available: Vec<LanguageIdentifier>,
    bundles: HashMap<LanguageIdentifier, Bundle>,
}

impl I18n {
    /// Bundles for `default` and every language in `enabled`, with `extra` `.ftl`
    /// sources (language code, source) laid over the built-in ones.
    ///
    /// # Errors
    ///
    /// When a language code or an `.ftl` source does not parse.
    pub fn new(default: &str, enabled: &[String], extra: &[(String, String)]) -> Result<Self, String> {
        let default = parse_language(default)?;
        let mut available = vec![default.clone()];
        for code in enabled {
            let language = parse_language(code)?;
            if !available.contains(&language) {
                available.push(language);
            }
        }
        let mut bundles = HashMap::new();
        for language in &available {
            bundles.insert(language.clone(), bundle(language, extra)?);
        }
        Ok(Self {
            default,
            available,
            bundles,
        })
    }

    /// The panel's languages: each code with its name in its own language (its
    /// `language-name` message, else the code), in the order they were enabled.
    pub fn languages(&self) -> Vec<(String, String)> {
        self.available
            .iter()
            .map(|code| {
                let code = code.to_string();
                let name = self.get(&code, "language-name", &[]);
                let name = if name == "language-name" {
                    code.to_uppercase()
                } else {
                    name
                };
                (code, name)
            })
            .collect()
    }

    /// The enabled language `code` names, if it is one.
    pub fn enabled(&self, code: &str) -> Option<String> {
        self.available
            .iter()
            .find(|own| own.to_string().eq_ignore_ascii_case(code))
            .map(ToString::to_string)
    }

    /// The language for a request: the best match for its `Accept-Language` header
    /// among the enabled languages, else the default.
    pub fn pick(&self, accept_language: Option<&str>) -> String {
        let requested = accept_language.map_or_else(Vec::new, parse_accepted_languages);
        negotiate_languages(
            &requested,
            &self.available,
            Some(&self.default),
            NegotiationStrategy::Lookup,
        )
        .first()
        .map_or_else(|| self.default.to_string(), ToString::to_string)
    }

    /// The message `key` in `lang`, with `args` filled in. A missing message shows as
    /// its key, so the page still renders and the gap is easy to spot.
    pub fn get(&self, lang: &str, key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
        let Some(bundle) = self.bundle(lang) else {
            return key.to_string();
        };
        let Some(pattern) = bundle.get_message(key).and_then(|message| message.value()) else {
            return key.to_string();
        };
        let mut fluent_args = FluentArgs::new();
        for (name, value) in args {
            fluent_args.set(*name, value.clone());
        }
        let mut errors = Vec::new();
        let text = bundle.format_pattern(pattern, Some(&fluent_args), &mut errors);
        if !errors.is_empty() {
            tracing::warn!(key, lang, ?errors, "a Navis message did not format cleanly");
        }
        text.into_owned()
    }

    /// `text` translated when it is the id of a message, else `text` itself: labels
    /// given in code can be plain text or message ids.
    pub fn text_or(&self, lang: &str, text: &str) -> String {
        let known = self.bundle(lang).is_some_and(|bundle| bundle.has_message(text));
        if known {
            self.get(lang, text, &[])
        } else {
            text.to_string()
        }
    }

    /// The message `key` in `lang` when the panel or the application has one.
    pub fn find(&self, lang: &str, key: &str) -> Option<String> {
        let known = self.bundle(lang).is_some_and(|bundle| bundle.has_message(key));
        known.then(|| self.get(lang, key, &[]))
    }

    fn bundle(&self, lang: &str) -> Option<&Bundle> {
        let language: LanguageIdentifier = lang.parse().ok()?;
        self.bundles.get(&language).or_else(|| self.bundles.get(&self.default))
    }
}

fn parse_language(code: &str) -> Result<LanguageIdentifier, String> {
    code.parse()
        .map_err(|error| format!("`{code}` is not a language code: {error}"))
}

/// One language's bundle: English first, then the language itself over it, then the
/// app's own sources for both.
fn bundle(language: &LanguageIdentifier, extra: &[(String, String)]) -> Result<Bundle, String> {
    let fallback: LanguageIdentifier = FALLBACK.parse().map_err(|_| "the fallback language")?;
    let mut bundle = Bundle::new_concurrent(vec![language.clone(), fallback.clone()]);
    // Bidi isolation marks around arguments would end up inside HTML attributes.
    bundle.set_use_isolating(false);
    let mut codes = vec![fallback.to_string()];
    if *language != fallback {
        codes.push(language.to_string());
    }
    for code in &codes {
        if let Some((_, source)) = BUILT_IN.iter().find(|(built_in, _)| built_in == code) {
            bundle.add_resource_overriding(resource(code, source)?);
        }
        for (extra_code, source) in extra {
            if extra_code == code {
                bundle.add_resource_overriding(resource(code, source)?);
            }
        }
    }
    Ok(bundle)
}

fn resource(code: &str, source: &str) -> Result<FluentResource, String> {
    FluentResource::try_new(source.to_string())
        .map_err(|(_, errors)| format!("the `{code}` translations do not parse: {errors:?}"))
}

/// Who reads a page: their language and the clock times are shown by.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    pub i18n: &'a I18n,
    pub lang: &'a str,
    pub zone: &'a laravel::time::tz::TimeZone,
}

impl<'a> Reader<'a> {
    /// What the application calls the columns of the resource at `slug`.
    pub(crate) const fn names(self, slug: &'a str) -> Names<'a> {
        Names {
            i18n: self.i18n,
            lang: self.lang,
            slug,
        }
    }
}

/// What the application calls a resource's columns, fields and values in the reader's language.
///
/// The application translates them in its own Fluent files, added with
/// [`Panel::translations`](crate::Panel::translations), under ids made of the resource's address
/// and the column: `products-price_cents = Ціна` for a column or field, and
/// `products-status-active = Активний` for one of a column's values.
pub(crate) struct Names<'a> {
    pub i18n: &'a I18n,
    pub lang: &'a str,
    /// The resource's address, such as `products`.
    pub slug: &'a str,
}

impl Names<'_> {
    /// A column's or a field's label: the application's message for it in this language, else
    /// the label given in code (which may itself be a message id), else its name in words.
    pub(crate) fn field(&self, name: &str, given: Option<&str>) -> String {
        if let Some(message) = self.i18n.find(self.lang, &format!("{}-{name}", self.slug)) {
            return message;
        }
        given.map_or_else(
            || crate::resource::words(name),
            |given| self.i18n.text_or(self.lang, given),
        )
    }

    /// How one of a column's values reads: the application's message for it, else `fallback`.
    pub(crate) fn value(&self, name: &str, value: &str, fallback: impl FnOnce() -> String) -> String {
        self.i18n
            .find(self.lang, &format!("{}-{name}-{value}", self.slug))
            .unwrap_or_else(fallback)
    }
}

/// Where a request keeps its language for the templates it renders.
pub(crate) const REQUEST_LANGUAGE: &str = "navis.language";

/// The language of the request being answered, which templates use when they name none.
fn request_language() -> String {
    laravel::context::get_hidden(REQUEST_LANGUAGE).unwrap_or_else(|| FALLBACK.to_owned())
}

/// `text(text=…, lang=…)` in templates: a message when `text` is a message id, else
/// `text` as it is; for labels an app gives as either.
pub(crate) fn text_function(i18n: &Arc<I18n>, kwargs: &Kwargs) -> Result<String, Error> {
    let text: &str = kwargs.get("text")?;
    let lang: Option<&str> = kwargs.get("lang")?;
    kwargs.assert_all_used()?;
    Ok(i18n.text_or(&lang.map_or_else(request_language, str::to_owned), text))
}

/// The `t` function for templates: `t(key=…, lang=…)`, with any other argument passed to the
/// message.
pub(crate) fn translate_function(i18n: &Arc<I18n>, kwargs: &Kwargs) -> Result<String, Error> {
    let key: &str = kwargs.get("key")?;
    let lang: Option<&str> = kwargs.get("lang")?;
    let mut args: Vec<(String, FluentValue<'static>)> = Vec::new();
    for name in kwargs.args() {
        if name == "key" || name == "lang" {
            continue;
        }
        let value: Value = kwargs.get(name)?;
        let value = match f64::try_from(value.clone()) {
            Ok(number) if value.is_number() => FluentValue::from(number),
            _ => FluentValue::from(value.as_str().map_or_else(|| value.to_string(), str::to_string)),
        };
        args.push((name.to_string(), value));
    }
    kwargs.assert_all_used()?;
    let borrowed: Vec<(&str, FluentValue<'static>)> = args
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();
    Ok(i18n.get(&lang.map_or_else(request_language, str::to_owned), key, &borrowed))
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
    use super::{BUILT_IN, I18n};
    use fluent_bundle::FluentResource;
    use fluent_bundle::FluentValue;

    fn message_ids(source: &str) -> Vec<String> {
        let resource = FluentResource::try_new(source.to_string()).expect("parses");
        resource
            .entries()
            .filter_map(|entry| match entry {
                fluent_syntax::ast::Entry::Message(message) => Some(message.id.name.to_string()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_language_parses_and_has_every_english_message() {
        let english = message_ids(BUILT_IN[0].1);
        for (code, source) in BUILT_IN {
            let ids = message_ids(source);
            for id in &english {
                assert!(ids.contains(id), "{code} lacks {id}");
            }
        }
    }

    #[test]
    fn messages_fall_back_to_english_and_can_be_replaced() {
        let extra = vec![("uk".to_string(), "auth-heading = Вхід до панелі".to_string())];
        let i18n = I18n::new("en", &["uk".to_string()], &extra).unwrap();

        assert_eq!(i18n.get("uk", "auth-heading", &[]), "Вхід до панелі");
        assert_eq!(i18n.get("uk", "no-such-message", &[]), "no-such-message");
        assert_eq!(
            i18n.get("de", "auth-email", &[]),
            "Email",
            "unknown languages use the default"
        );
    }

    #[test]
    fn labels_are_translated_only_when_they_are_message_ids() {
        let extra = vec![("uk".to_string(), "products = Товари".to_string())];
        let i18n = I18n::new("en", &["uk".to_string()], &extra).unwrap();

        assert_eq!(i18n.text_or("uk", "products"), "Товари");
        assert_eq!(i18n.text_or("uk", "Price"), "Price");
    }

    #[test]
    fn plurals_follow_each_language() {
        let i18n = I18n::new("en", &["uk".to_string()], &[]).unwrap();
        let throttled =
            |lang, seconds: i64| i18n.get(lang, "auth-throttled", &[("seconds", FluentValue::from(seconds))]);

        assert_eq!(
            throttled("en", 1),
            "Too many login attempts. Please try again in 1 second."
        );
        assert_eq!(
            throttled("en", 42),
            "Too many login attempts. Please try again in 42 seconds."
        );
        assert!(throttled("uk", 1).ends_with("1 секунду."), "{}", throttled("uk", 1));
        assert!(throttled("uk", 3).ends_with("3 секунди."), "{}", throttled("uk", 3));
        assert!(throttled("uk", 11).ends_with("11 секунд."), "{}", throttled("uk", 11));
    }

    #[test]
    fn the_browser_language_is_picked_among_the_enabled_ones() {
        let i18n = I18n::new("en", &["uk".to_string()], &[]).unwrap();

        assert_eq!(i18n.pick(Some("uk-UA,uk;q=0.9,en;q=0.8")), "uk");
        assert_eq!(i18n.pick(Some("de-DE,de;q=0.9")), "en");
        assert_eq!(i18n.pick(None), "en");

        let only_default = I18n::new("uk", &[], &[]).unwrap();
        assert_eq!(only_default.pick(Some("en")), "uk");
    }

    #[test]
    fn bad_sources_are_reported() {
        assert!(I18n::new("not a language!", &[], &[]).is_err());
        let broken = vec![("en".to_string(), "= no id".to_string())];
        assert!(I18n::new("en", &[], &broken).is_err());
    }
}

#[cfg(test)]
mod built_in_tests {
    use super::BUILT_IN;

    fn keys(source: &str) -> std::collections::BTreeSet<&str> {
        source
            .lines()
            .filter_map(|line| line.split_once(" = ").map(|(key, _)| key.trim()))
            .filter(|key| !key.is_empty() && !key.starts_with('#') && !key.starts_with(' '))
            .collect()
    }

    /// Every built-in language has every message, and no message English lacks, so no
    /// text ever shows up untranslated.
    #[test]
    fn every_built_in_language_has_every_message() {
        let english = keys(BUILT_IN[0].1);
        assert!(english.len() > 50);
        for (code, source) in &BUILT_IN[1..] {
            let own = keys(source);
            let missing: Vec<_> = english.difference(&own).collect();
            let extra: Vec<_> = own.difference(&english).collect();
            assert!(missing.is_empty(), "`{code}` lacks {missing:?}");
            assert!(extra.is_empty(), "`{code}` has messages English lacks: {extra:?}");
        }
    }
}
