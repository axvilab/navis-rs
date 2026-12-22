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
//! The panel's own texts are built in for German, Spanish, French, Italian, Japanese, Dutch,
//! Polish, Brazilian Portuguese (`pt_BR`), Turkish, Ukrainian and Simplified Chinese (`zh_CN`),
//! one file each in `navis/lang/`; [`Language`] names them. An application adds its texts, and
//! words any of the panel's differently, with [`Panel::translations`](crate::Panel::translations).
//! When the
//! framework ships its own translations, this module gives way to them.

use std::borrow::Cow;
use std::collections::HashMap;

use laravel::str::Str;
use laravel::view::minijinja::value::{Kwargs, Value, from_args};
use laravel::view::minijinja::{Error, State};

use crate::Language;
use crate::form::Money;
use crate::format::Formats;

/// The translations built into the crate. English needs no file: it is the keys.
const BUILT_IN: [(Language, &str); 11] = [
    (Language::De, include_str!("../lang/de.json")),
    (Language::Es, include_str!("../lang/es.json")),
    (Language::Fr, include_str!("../lang/fr.json")),
    (Language::It, include_str!("../lang/it.json")),
    (Language::Ja, include_str!("../lang/ja.json")),
    (Language::Nl, include_str!("../lang/nl.json")),
    (Language::Pl, include_str!("../lang/pl.json")),
    (Language::PtBr, include_str!("../lang/pt_BR.json")),
    (Language::Tr, include_str!("../lang/tr.json")),
    (Language::Uk, include_str!("../lang/uk.json")),
    (Language::ZhCn, include_str!("../lang/zh_CN.json")),
];

/// The language texts are written in.
pub const FALLBACK: &str = "en";

/// The panel's languages and their texts.
pub struct I18n {
    default: String,
    available: Vec<Language>,
    /// For each language, its translations: the panel's, with the application's laid over them.
    texts: HashMap<String, HashMap<String, String>>,
}

impl I18n {
    /// The panel's `languages`, the first the default (English when there are none), with the
    /// application's `extra` translations (language, JSON) laid over the built-in ones.
    ///
    /// # Errors
    ///
    /// When a language code isn't one, a language is listed twice, a language of the
    /// application's own has no translations, or a source isn't a JSON object of texts.
    pub fn new(languages: &[Language], extra: &[(Language, String)]) -> Result<Self, String> {
        let mut available: Vec<Language> = Vec::new();
        for language in languages {
            // `Language::Custom("de")` written by hand is still German.
            let language = Language::custom(language.code());
            if !language.is_valid() {
                return Err(format!("`{language}` is not a language code"));
            }
            if available.contains(&language) {
                return Err(format!("`{language}` is listed twice in `Panel::languages`"));
            }
            available.push(language);
        }
        if available.is_empty() {
            available.push(Language::En);
        }
        let mut texts: HashMap<String, HashMap<String, String>> = HashMap::new();
        let sources = BUILT_IN.iter().map(|(language, source)| (language.clone(), *source));
        let extra = extra
            .iter()
            .map(|(language, source)| (Language::custom(language.code()), source.as_str()));
        for (language, source) in sources.chain(extra) {
            if !language.is_valid() {
                return Err(format!("`{language}` is not a language code"));
            }
            let parsed: HashMap<String, String> = serde_json::from_str(source)
                .map_err(|error| format!("the `{language}` translations aren't a JSON object of texts: {error}"))?;
            texts.entry(language.code().to_owned()).or_default().extend(parsed);
        }
        if let Some(bare) = available
            .iter()
            .find(|language| !language.is_built_in() && !texts.contains_key(language.code()))
        {
            return Err(format!(
                "`{bare}` is enabled, but the panel has no texts in it; add them with \
                 `Panel::translations(Language::custom(\"{bare}\"), include_str!(..))`"
            ));
        }
        Ok(Self {
            default: available[0].code().to_owned(),
            available,
            texts,
        })
    }

    /// The panel's languages, in the order they were enabled.
    pub fn languages(&self) -> &[Language] {
        &self.available
    }

    /// The enabled language a code or tag names, by its code: `pt-BR` and `pt_br` name `pt_BR`.
    pub fn enabled(&self, code: &str) -> Option<String> {
        let wanted = Language::custom(code);
        self.available
            .iter()
            .find(|own| own.code().eq_ignore_ascii_case(wanted.code()))
            .map(|own| own.code().to_owned())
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
        fill(self.translated(lang, text).0, args)
    }

    /// The form of `text` for `count` in `lang`, with `:count` and the other placeholders filled
    /// in. The forms are separated by bars, as many as the language has: two in English (one,
    /// other), three in Ukrainian (one, few, many).
    pub fn choice(&self, lang: &str, text: &str, count: i64, args: &[(&str, String)]) -> String {
        // The forms are the language's they come from.
        let (translated, rules) = self.translated(lang, text);
        let forms: Vec<&str> = translated.split('|').collect();
        let form = forms[plural_index(rules, count).min(forms.len() - 1)];
        let mut all = vec![("count", count.to_string())];
        all.extend(args.iter().map(|(name, value)| (*name, value.clone())));
        fill(form, &all)
    }

    /// `text` as `lang` itself or its language without a region translates it, when one does:
    /// a phrase an application words for one language, which another language doesn't borrow.
    pub fn own(&self, lang: &str, text: &str) -> Option<String> {
        [lang, base(lang)]
            .iter()
            .find_map(|code| self.texts.get(*code)?.get(text))
            .cloned()
    }

    /// `text` as `lang`, its language without a region and then the default translate it, with the
    /// language it came out in. Texts are written in English, so an English reader gets one
    /// nobody reworded as written, not in the default language.
    fn translated<'a>(&'a self, lang: &'a str, text: &'a str) -> (&'a str, &'a str) {
        let default = if is_english(lang) {
            FALLBACK
        } else {
            self.default.as_str()
        };
        [lang, base(lang), default]
            .into_iter()
            .find_map(|code| Some((self.texts.get(code)?.get(text)?.as_str(), code)))
            .unwrap_or((text, FALLBACK))
    }
}

/// Whether `lang` is English, the language the panel's texts are written in.
pub(crate) fn is_english(lang: &str) -> bool {
    base(lang) == FALLBACK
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
        let upper_name = name.to_uppercase();
        let mut title_name = (*name).to_owned();
        if let Some(first) = title_name.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        out = out
            .replace(&format!(":{upper_name}"), &value.to_uppercase())
            .replace(&format!(":{title_name}"), &value.upper_first())
            .replace(&format!(":{name}"), value);
    }
    out
}

/// The first placeholder of `text`, `:name` in any case, that isn't one of `fills`.
pub(crate) fn unfilled<'a>(text: &'a str, fills: &[&str]) -> Option<&'a str> {
    text.match_indices(':').find_map(|(at, _)| {
        let rest = &text[at + 1..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphabetic() || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        let known = name.is_empty() || fills.iter().any(|fill| fill.eq_ignore_ascii_case(name));
        (!known).then_some(name)
    })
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

/// Who reads a page: their language and the clock times are shown by.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    pub i18n: &'a I18n,
    pub lang: &'a str,
    pub zone: &'a laravel::time::tz::TimeZone,
    /// The panel, whose other resources a form's pickers pick from.
    pub panel: &'a crate::panel::Settings,
    /// The addresses of the resources the reader may see.
    pub visible: &'a [String],
    /// What the form sent, when it is drawn again with what is wrong in it: its pickers show
    /// the records it picked, which the record doesn't hold yet.
    pub sent: Option<&'a serde_json::Map<String, serde_json::Value>>,
    /// What ties a new record to the list it is created from, which nothing sent changes.
    pub tied: Option<&'a crate::resource::Fill>,
}

impl<'a> Reader<'a> {
    /// The panel's resources, and those the reader sees.
    pub(crate) const fn seen(self) -> crate::resource::Seen<'a> {
        crate::resource::Seen {
            resources: &self.panel.resources,
            visible: self.visible,
        }
    }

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
pub(crate) fn request_language() -> String {
    laravel::context::get_hidden(REQUEST_LANGUAGE).unwrap_or_else(|| FALLBACK.to_owned())
}

/// A template's named arguments as placeholder values, leaving out `lang`, and `count` when it
/// picks a form.
fn placeholders(kwargs: &Kwargs, counting: bool) -> Result<Vec<(&str, String)>, Error> {
    let mut args = Vec::new();
    for name in kwargs.args() {
        if name == "lang" || (counting && name == "count") {
            continue;
        }
        let value: Value = kwargs.get(name)?;
        let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        args.push((name, text));
    }
    Ok(args)
}

/// Whether the panel answers this request, rather than the application's own pages.
fn in_panel() -> bool {
    laravel::context::get_hidden::<String>(REQUEST_LANGUAGE).is_some()
}

/// `__("Saved")` in templates, with placeholder values as named arguments:
/// `__("Delete “:title”?", title=record.title)`. `lang=` picks a language other than the request's.
/// Outside the panel, without a `lang=`, it is the `framework`'s own, which reads the application's `lang` directory.
pub(crate) fn get_function(
    i18n: &I18n,
    framework: Option<&Value>,
    state: &State<'_, '_>,
    args: &[Value],
) -> Result<Value, Error> {
    let (text, kwargs): (&str, Kwargs) = from_args(args)?;
    let lang: Option<String> = kwargs.get("lang")?;
    if let Some(framework) = framework.filter(|_| lang.is_none() && !in_panel()) {
        return framework.call(state, args);
    }
    let args = placeholders(&kwargs, false)?;
    kwargs.assert_all_used()?;
    Ok(i18n.get(&lang.unwrap_or_else(request_language), text, &args).into())
}

/// `trans_choice("1 record selected|:count records selected", count)` in templates. With the count
/// first, `trans_choice(count, ":count comment", ":count comments")`, it is the `framework`'s own.
pub(crate) fn choice_function(
    i18n: &I18n,
    framework: Option<&Value>,
    state: &State<'_, '_>,
    args: &[Value],
) -> Result<Value, Error> {
    if let Some(framework) = framework.filter(|_| args.first().is_some_and(Value::is_number)) {
        return framework.call(state, args);
    }
    let (text, count, kwargs): (&str, Option<i64>, Kwargs) = from_args(args)?;
    let lang: Option<String> = kwargs.get("lang")?;
    let named: Option<i64> = kwargs.get("count")?;
    let args = placeholders(&kwargs, true)?;
    kwargs.assert_all_used()?;
    let count = count.or(named).unwrap_or_default();
    Ok(i18n
        .choice(&lang.unwrap_or_else(request_language), text, count, &args)
        .into())
}

/// Whether `lang` is written right to left: Arabic, Hebrew, Persian, Urdu and the
/// Kurdish and other languages written in their scripts.
pub fn is_rtl(lang: &str) -> bool {
    let lang = base(lang).to_ascii_lowercase();
    matches!(
        lang.as_str(),
        "ar" | "he" | "fa" | "ur" | "ckb" | "ku" | "ps" | "sd" | "yi" | "dv" | "ug"
    )
}

/// The framework's messages for a form's fields, in English, the way the translations key them.
/// Its messages name a field by its name in words (`customer_id` reads "customer id"); the panel
/// names it by its label instead, in the reader's language. Laravel Rust has no translations of
/// its messages and no way to give them per language, so the panel knows its rules' English
/// templates and finds which one a message is. Those naming another field (`:other`) are left
/// out: they would still name it in English words.
const MESSAGES: [&str; 59] = [
    "The :attribute field is required.",
    "The :attribute field must be at least :min.",
    "The :attribute field must not be greater than :max.",
    "The :attribute field must be at least :min characters.",
    "The :attribute field must not be greater than :max characters.",
    "The :attribute field must be between :min and :max.",
    "The :attribute field must be a valid email address.",
    "The :attribute field must be a valid URL.",
    "The :attribute field must be an integer.",
    "The :attribute field must be a number.",
    "The :attribute field must be a valid date.",
    "The :attribute field must be a date after :date.",
    "The :attribute field must be a date before :date.",
    "The :attribute field must be a date after or equal to :date.",
    "The :attribute field must be a date before or equal to :date.",
    "The selected :attribute is invalid.",
    "The :attribute has already been taken.",
    "The :attribute field format is invalid.",
    "The :attribute field confirmation does not match.",
    "The :attribute field must be true or false.",
    "The :attribute field must have at least :min items.",
    "The :attribute field must not have more than :max items.",
    "The :attribute field must be an image.",
    "The :attribute field must be a file of type: :values.",
    "The :attribute field must not be greater than :max kilobytes.",
    "The :attribute field is invalid.",
    "The :attribute field must have :decimal decimal places.",
    "The :attribute field must have a value.",
    "The :attribute field must be a string.",
    "The :attribute field must be accepted.",
    "The :attribute field must be declined.",
    "The :attribute field must be :digits digits.",
    "The :attribute field must be between :min and :max digits.",
    "The :attribute field must only contain letters.",
    "The :attribute field must only contain letters and numbers.",
    "The :attribute field must only contain letters, numbers, dashes, and underscores.",
    "The :attribute field must be lowercase.",
    "The :attribute field must be uppercase.",
    "The :attribute field must be a valid UUID.",
    "The :attribute field must be a date after today.",
    "The :attribute field must be a date before today.",
    "The :attribute field must be a date after or equal to today.",
    "The :attribute field must be a date before or equal to today.",
    "The :attribute field must match the format :format.",
    "The :attribute field must be greater than :value.",
    "The :attribute field must be greater than or equal to :value.",
    "The :attribute field must be less than :value.",
    "The :attribute field must be less than or equal to :value.",
    "The :attribute field must be a multiple of :value.",
    "The :attribute field has a duplicate value.",
    "The :attribute field must be a file.",
    "The :attribute field must be at least :min kilobytes.",
    "The :attribute field must have one of the following extensions: :values.",
    "The :attribute field must start with one of the following: :values.",
    "The :attribute field must end with one of the following: :values.",
    "The :attribute field is prohibited.",
    "The :attribute field must be a valid timezone.",
    // The `current_password` rule's, and a reset token's that another request used first.
    "The password is incorrect.",
    "This password reset token is invalid.",
];

/// What the framework says of a value that is no number, and what a money field says instead: its
/// amount is typed with a fraction even where the input struct keeps whole cents.
const NOT_A_NUMBER: [&str; 2] = [
    "The :attribute field must be an integer.",
    "The :attribute field must be a number.",
];
const NOT_AN_AMOUNT: &str = "The :attribute field must be a valid amount.";

/// The messages whose bounds are values of the field, which a money field says as amounts: 100
/// cents as `1.00`.
const BOUNDS: [&str; 8] = [
    "The :attribute field must be at least :min.",
    "The :attribute field must not be greater than :max.",
    "The :attribute field must be between :min and :max.",
    "The :attribute field must be greater than :value.",
    "The :attribute field must be greater than or equal to :value.",
    "The :attribute field must be less than :value.",
    "The :attribute field must be less than or equal to :value.",
    "The :attribute field must be a multiple of :value.",
];

/// What the messages about a field call it.
#[derive(Clone, Debug)]
pub(crate) struct Label {
    pub text: String,
    /// How the field keeps its amount, when it is money.
    pub money: Option<Money>,
}

/// `errors` with each field named by its label in `labels` (the field's name and its label in
/// `lang`), and the framework's messages translated. Another of the framework's messages gets the
/// label in place of the field's name in words; a message the application wrote is shown as
/// written.
pub(crate) fn relabel<F: AsRef<str>>(
    errors: laravel::validation::InvalidInput,
    labels: &[(F, Label)],
    i18n: &I18n,
    lang: &str,
) -> laravel::validation::InvalidInput {
    let mut out = laravel::validation::InvalidInput::new();
    for (field, messages) in errors.errors() {
        let label = label_of(field, labels);
        for message in messages {
            let message = match label {
                Some(label) => relabelled(message, &in_words(field, message), label, i18n, lang),
                None => message.clone(),
            };
            out.add(field.clone(), message);
        }
    }
    if errors.form() == "default" {
        out
    } else {
        out.for_form(errors.form())
    }
}

/// The errors the session flashed for every form (`{form: {field: [message]}}`), relabelled as
/// [`relabel`] does. A page's form goes back to its page the framework's way, with its messages
/// in English and its fields named by their names in words, since the framework has no
/// translations of its own; the page, which knows its fields' labels, says them again here.
pub(crate) fn relabel_flashed<F: AsRef<str>>(
    forms: serde_json::Value,
    labels: &[(F, Label)],
    i18n: &I18n,
    lang: &str,
) -> serde_json::Value {
    let serde_json::Value::Object(mut forms) = forms else {
        return forms;
    };
    for fields in forms.values_mut() {
        let serde_json::Value::Object(fields) = fields else {
            continue;
        };
        for (field, messages) in fields.iter_mut() {
            let Some(label) = label_of(field, labels) else {
                continue;
            };
            let serde_json::Value::Array(messages) = messages else {
                continue;
            };
            for message in messages {
                if let Some(text) = message.as_str() {
                    *message = relabelled(text, &in_words(field, text), label, i18n, lang).into();
                }
            }
        }
    }
    serde_json::Value::Object(forms)
}

/// The label of the field an error is about, `lines.2.quantity` by that of `lines.*.quantity`.
fn label_of<'a, F: AsRef<str>>(field: &str, labels: &'a [(F, Label)]) -> Option<&'a Label> {
    let of = |wanted: &str| {
        let found = labels.iter().find(|(name, _)| name.as_ref() == wanted);
        found.map(|(_, label)| label)
    };
    of(field).or_else(|| {
        let mut parts = field.split('.');
        let (list, index, name) = (parts.next()?, parts.next()?, parts.next()?);
        index.parse::<usize>().ok()?;
        of(&format!("{list}.*.{name}"))
    })
}

/// The field's name as `message` has it: in words, or, for a field of a row that couldn't be read,
/// as it is, `lines.2.unit_price`.
fn in_words<'a>(field: &'a str, message: &str) -> Cow<'a, str> {
    if message.contains(field) {
        field.into()
    } else {
        field.replace('_', " ").into()
    }
}

/// One message about the field named `words` in a message, as `label` in `lang`.
fn relabelled(message: &str, words: &str, label: &Label, i18n: &I18n, lang: &str) -> String {
    let mut known: Vec<&str> = MESSAGES.to_vec();
    // The longest first: "at least :min characters" before "at least :min"; of two as long,
    // the one with fewer placeholders: "after today" before "after :date".
    known.sort_by_key(|template| (std::cmp::Reverse(template.len()), template.matches(':').count()));
    for template in known {
        if let Some(mut values) = values_in(template, message, words) {
            let mut template = template;
            if let Some(money) = &label.money {
                if NOT_A_NUMBER.contains(&template) {
                    template = NOT_AN_AMOUNT;
                }
                if BOUNDS.contains(&template) {
                    let formats = Formats::new(lang);
                    for (_, bound) in &mut values {
                        *bound = money.as_shown(bound, &formats);
                    }
                }
            }
            values.push(("attribute", label.text.clone()));
            return i18n.get(lang, template, &values);
        }
    }
    if said_by_the_framework(message, words) {
        return replace_word(message, words, &label.text);
    }
    message.to_owned()
}

/// Whether `message` is said the way the framework's own messages about the field named `words`
/// are, such as "The password field must match password confirmation.", which the panel has no
/// template of. A message the application wrote is not, even when it names the field.
fn said_by_the_framework(message: &str, words: &str) -> bool {
    let Some(rest) = message.strip_prefix("The ").and_then(|rest| rest.strip_prefix(words)) else {
        return false;
    };
    rest.starts_with(" field ") || rest.starts_with(" must ")
}

/// The values of a template's placeholders in `message`, when the message is the template with
/// `:attribute` read as `words`.
fn values_in(template: &str, message: &str, words: &str) -> Option<Vec<(&'static str, String)>> {
    let pieces = pieces(template);
    let mut values = Vec::new();
    let mut rest = message;
    for (at, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Text(text) => rest = rest.strip_prefix(text)?,
            Piece::Value("attribute") => rest = rest.strip_prefix(words)?,
            Piece::Value(name) => {
                // A value runs to the text after it, or to the end.
                let end = match pieces.get(at + 1) {
                    Some(Piece::Text(text)) => rest.find(text)?,
                    Some(Piece::Value(_)) => return None,
                    None => rest.len(),
                };
                if end == 0 {
                    return None;
                }
                values.push((*name, rest[..end].to_owned()));
                rest = &rest[end..];
            }
        }
    }
    rest.is_empty().then_some(values)
}

/// A part of a message template: text, or a placeholder such as `:min`.
enum Piece<'a> {
    Text(&'a str),
    Value(&'static str),
}

/// A template in its parts.
fn pieces(template: &str) -> Vec<Piece<'_>> {
    // `values` before `value`, which it starts with.
    const NAMES: [&str; 9] = [
        "attribute",
        "decimal",
        "values",
        "value",
        "digits",
        "format",
        "date",
        "min",
        "max",
    ];
    let mut pieces = Vec::new();
    let mut text_from = 0;
    let mut at = 0;
    while let Some(colon) = template[at..].find(':').map(|found| at + found) {
        at = colon + 1;
        let Some(name) = NAMES.iter().find(|name| template[at..].starts_with(**name)) else {
            continue;
        };
        if text_from < colon {
            pieces.push(Piece::Text(&template[text_from..colon]));
        }
        pieces.push(Piece::Value(name));
        at += name.len();
        text_from = at;
    }
    if text_from < template.len() {
        pieces.push(Piece::Text(&template[text_from..]));
    }
    pieces
}

/// `message` with `words`, where they stand as words of their own, put as `label`.
fn replace_word(message: &str, words: &str, label: &str) -> String {
    let Some(at) = message.match_indices(words).map(|(at, _)| at).find(|at| {
        let before = message[..*at].chars().next_back();
        let after = message[at + words.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    }) else {
        return message.to_owned();
    };
    format!("{}{label}{}", &message[..at], &message[at + words.len()..])
}

#[cfg(test)]
mod tests {
    use super::{BUILT_IN, I18n, Label, fill, plural_index, relabel, unfilled, values_in};
    use crate::form::Money;
    use crate::{Currency, Language};

    #[test]
    fn a_question_names_only_what_its_kind_fills() {
        let fills = ["title", "count"];
        assert_eq!(unfilled("Refund :title?", &fills), None);
        assert_eq!(unfilled(":Title, :COUNT of them at 10:30: sure?", &fills), None);
        assert_eq!(unfilled("Restock :titel?", &fills), Some("titel"));
        assert_eq!(unfilled("Archive :count :plural?", &fills), Some("plural"));
    }

    fn label(text: &str) -> Label {
        Label {
            text: text.to_owned(),
            money: None,
        }
    }

    /// A framework message is found by its template and said again with the field's label, in
    /// the language asked; one the panel has no template of only gets the label; a message the
    /// application wrote is shown as written, also where it names the field.
    #[test]
    fn messages_name_a_field_by_its_label() {
        let i18n = I18n::new(&[Language::En, Language::Uk], &[]).unwrap();
        let labels = [
            ("customer_id", label("Customer")),
            ("name", label("Name")),
            ("bot_token", label("Bot token")),
        ];
        let errors = laravel::validation::InvalidInput::new()
            .with("customer_id", "The customer id field is required.")
            .with("name", "The name field must be at least 3 characters.")
            .with("name", "The name field must be at least 3.")
            .with("name", "The name field must match name confirmation.")
            .with("name", "The name has a word the shop doesn't sell.")
            .with("bot_token", "Telegram needs a bot token.")
            .with("other", "The other field is required.");
        let en = relabel(errors.clone(), &labels, &i18n, "en");
        assert_eq!(en.errors()["customer_id"], ["The Customer field is required."]);
        assert_eq!(
            en.errors()["name"],
            [
                "The Name field must be at least 3 characters.",
                "The Name field must be at least 3.",
                "The Name field must match name confirmation.",
                "The name has a word the shop doesn't sell.",
            ]
        );
        assert_eq!(en.errors()["bot_token"], ["Telegram needs a bot token."]);
        assert_eq!(en.errors()["other"], ["The other field is required."]);
        let uk = relabel(errors, &labels, &i18n, "uk");
        assert_eq!(uk.errors()["customer_id"], ["Поле «Customer» обов’язкове."]);
        assert_eq!(uk.errors()["name"][0], "Поле «Name» має містити щонайменше 3 символів.");
    }

    /// A money field speaks of amounts as its box shows them, not of the cents it keeps.
    #[test]
    fn messages_about_money_speak_of_amounts() {
        let i18n = I18n::new(&[Language::En, Language::Uk], &[]).unwrap();
        let money = |minor| Label {
            text: "Price".to_owned(),
            money: Some(Money {
                field: "price",
                currency: Currency::USD,
                minor,
            }),
        };
        let errors = laravel::validation::InvalidInput::new()
            .with("price", "The price field must be an integer.")
            .with("price", "The price field must be at least 150.")
            .with("price", "The price field must be between 5 and 10000.");
        let said =
            |minor, lang| relabel(errors.clone(), &[("price", money(minor))], &i18n, lang).errors()["price"].clone();
        assert_eq!(
            said(true, "en"),
            [
                "The Price field must be a valid amount.",
                "The Price field must be at least 1.50.",
                "The Price field must be between 0.05 and 100.00.",
            ]
        );
        assert_eq!(said(false, "en")[1], "The Price field must be at least 150.00.");
        assert_eq!(said(true, "uk")[0], "Поле «Price» має бути правильною сумою.");
        assert!(said(true, "uk")[1].contains("1,50"), "{:?}", said(true, "uk"));
    }

    /// Of two templates as long, the one without a placeholder where the message has a word:
    /// "after today" is not "after :date" with `today` as the date.
    #[test]
    fn a_message_is_read_by_the_closest_template() {
        let i18n = I18n::new(&[Language::En, Language::Uk], &[]).unwrap();
        let labels = [("ships_on", label("Ships on")), ("code", label("Code"))];
        let errors = laravel::validation::InvalidInput::new()
            .with("ships_on", "The ships on field must be a date after today.")
            .with("ships_on", "The ships on field must be a date after 2026-12-01.")
            .with("code", "The code field must be greater than or equal to 5.")
            .with("code", "The code field must be 4 digits.")
            .with("code", "The code field must start with one of the following: A, B.");
        let uk = relabel(errors, &labels, &i18n, "uk");
        assert_eq!(
            uk.errors()["ships_on"],
            [
                "Поле «Ships on» має містити дату після сьогоднішньої.",
                "Поле «Ships on» має містити дату після 2026-12-01.",
            ]
        );
        assert_eq!(
            uk.errors()["code"],
            [
                "Поле «Code» має бути не менше 5.",
                "Поле «Code» має містити 4 цифр.",
                "Поле «Code» має починатися з одного з таких значень: A, B.",
            ]
        );
    }

    #[test]
    fn a_template_with_a_value_after_a_colon_is_read() {
        let values = values_in(
            "The :attribute field must be a file of type: :values.",
            "The photo field must be a file of type: jpg, png.",
            "photo",
        );
        assert_eq!(values, Some(vec![("values", "jpg, png".to_owned())]));
    }

    fn ukrainian() -> I18n {
        I18n::new(&[Language::En, Language::Uk], &[]).unwrap()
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
        let extra = vec![(Language::Uk, r#"{ "Price": "Ціна", "Saved": "Готово" }"#.to_owned())];
        let i18n = I18n::new(&[Language::En, Language::Uk], &extra).unwrap();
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
    fn english_stays_english_when_another_language_is_the_default() {
        let i18n = I18n::new(&[Language::Uk, Language::En], &[]).unwrap();
        assert_eq!(i18n.get("uk", "Save", &[]), "Зберегти");
        assert_eq!(i18n.get("en", "Save", &[]), "Save");
        assert_eq!(i18n.get("en-GB", "Save", &[]), "Save");
    }

    #[test]
    fn a_text_of_the_default_language_counts_by_its_rules() {
        let czech = Language::custom("cs");
        let extra = [(czech.clone(), r#"{"Save": "Uložit"}"#.to_owned())];
        let i18n = I18n::new(&[Language::Uk, czech], &extra).unwrap();
        let selected = |count| i18n.choice("cs", "1 record selected|:count records selected", count, &[]);
        assert_eq!(selected(21), "Вибрано 21 запис");
    }

    #[test]
    fn the_browser_language_is_picked_among_the_enabled_ones() {
        let i18n = ukrainian();
        assert_eq!(i18n.pick(Some("uk-UA,uk;q=0.9,en;q=0.8")), "uk");
        assert_eq!(i18n.pick(Some("de-DE,de;q=0.9,uk;q=0.5")), "uk");
        assert_eq!(i18n.pick(Some("de-DE,de;q=0.9")), "en");
        assert_eq!(i18n.pick(None), "en");
        assert_eq!(I18n::new(&[Language::Uk], &[]).unwrap().pick(Some("en")), "uk");
        assert_eq!(
            I18n::new(&[], &[]).unwrap().pick(Some("uk")),
            "en",
            "English when none is named"
        );
    }

    #[test]
    fn languages_name_themselves() {
        assert_eq!(ukrainian().languages(), [Language::En, Language::Uk]);
    }

    #[test]
    fn bad_sources_are_reported() {
        assert!(I18n::new(&[Language::custom("not a language!")], &[]).is_err());
        assert!(I18n::new(&[Language::En], &[(Language::Uk, "[1, 2]".to_owned())]).is_err());
    }

    #[test]
    fn a_language_without_texts_or_listed_twice_stops_the_panel() {
        let czech = Language::custom("cs");
        let error = I18n::new(&[Language::En, czech.clone()], &[]).err().unwrap();
        assert!(
            error.contains("`cs` is enabled") && error.contains("Panel::translations"),
            "{error}"
        );
        let texts = vec![(czech.clone(), r#"{ "Saved": "Uloženo" }"#.to_owned())];
        let i18n = I18n::new(&[Language::En, czech], &texts).unwrap();
        assert_eq!(i18n.get("cs", "Saved", &[]), "Uloženo");
        let error = I18n::new(&[Language::Uk, Language::En, Language::custom("uk")], &[])
            .err()
            .unwrap();
        assert!(error.contains("`uk` is listed twice"), "{error}");
    }

    /// Every text the panel shows is translated into every built-in language.
    #[test]
    fn built_in_translations_are_whole() {
        let english_texts = english_texts();
        for (language, source) in BUILT_IN {
            let code = language.code();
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

    /// Every built-in language translates exactly the texts Ukrainian does, keeps their
    /// placeholders and gives a counted text as many forms as the language has.
    #[test]
    fn built_in_languages_match_ukrainian() {
        let parse =
            |source: &str| -> std::collections::BTreeMap<String, String> { serde_json::from_str(source).unwrap() };
        let ukrainian = parse(
            BUILT_IN
                .iter()
                .find(|(language, _)| *language == Language::Uk)
                .unwrap()
                .1,
        );
        for (language, source) in BUILT_IN {
            let code = language.code();
            let texts = parse(source);
            let missing: Vec<&String> = ukrainian.keys().filter(|key| !texts.contains_key(*key)).collect();
            let extra: Vec<&String> = texts.keys().filter(|key| !ukrainian.contains_key(*key)).collect();
            assert!(missing.is_empty(), "`{code}` lacks {missing:?}");
            assert!(extra.is_empty(), "`{code}` has texts Ukrainian doesn't: {extra:?}");
            for (english, translated) in &texts {
                assert!(!translated.trim().is_empty(), "`{code}`: {english:?} is empty");
                let used = placeholder_names(translated);
                for name in placeholder_names(english) {
                    // A model's name may be left out where the language would have to inflect it.
                    let optional = matches!(name.as_str(), "label" | "model" | "plural");
                    assert!(
                        optional || used.contains(&name),
                        "`{code}`: {translated:?} lacks :{name} from {english:?}"
                    );
                }
                if english.contains('|') {
                    let forms = translated.split('|').count();
                    assert_eq!(forms, plural_forms(code), "`{code}`: {translated:?} has {forms} forms");
                }
            }
        }
    }

    /// How many forms a counted text has in a language: as many as `plural_index` tells apart.
    fn plural_forms(code: &str) -> usize {
        (0..200)
            .map(|count| plural_index(code, count))
            .max()
            .unwrap_or_default()
            + 1
    }

    #[test]
    fn every_built_in_language_is_offered_by_its_own_name() {
        let all: Vec<Language> = Language::built_in().collect();
        let i18n = I18n::new(&all, &[]).unwrap();
        let names: Vec<String> = i18n.languages().iter().map(Language::name).collect();
        assert_eq!(
            names,
            [
                "English",
                "Українська",
                "Deutsch",
                "Español",
                "Français",
                "Italiano",
                "日本語",
                "Nederlands",
                "Polski",
                "Português (Brasil)",
                "Türkçe",
                "简体中文"
            ]
        );
        assert_eq!(i18n.pick(Some("pt-BR,pt;q=0.9")), "pt_BR");
        assert_eq!(i18n.pick(Some("zh-CN,zh;q=0.9")), "zh_CN");
        assert_eq!(i18n.pick(Some("pt_br")), "pt_BR");
        assert_eq!(i18n.enabled("pt-br").as_deref(), Some("pt_BR"));
        assert_eq!(i18n.get("pt_BR", "Saved", &[]), "Salvo");
        assert_eq!(
            i18n.get("de", "Delete selected :plural", &[("plural", "produkte".to_owned())]),
            "Ausgewählte Produkte löschen?"
        );
        let selected = |lang, count| i18n.choice(lang, "1 record selected|:count records selected", count, &[]);
        assert_eq!(selected("pl", 1), "Wybrano 1 rekord");
        assert_eq!(selected("pl", 3), "Wybrano 3 rekordy");
        assert_eq!(selected("pl", 5), "Wybrano 5 rekordów");
        assert_eq!(selected("fr", 0), "0 enregistrement sélectionné");
        assert_eq!(selected("pt_BR", 2), "2 registros selecionados");
        assert_eq!(selected("ja", 7), "7件を選択中");
    }

    /// The English texts the panel's templates and code show.
    fn english_texts() -> Vec<String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        // The default texts of a form's button and of an empty choice, which the code picks by value.
        let mut found = vec!["Save".to_owned(), "Apply".to_owned(), "None".to_owned()];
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
            // Examples in comments aren't texts the panel shows either.
            let source: String = std::fs::read_to_string(&path)
                .unwrap_or_default()
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            // `__("…"` and `trans_choice("…"` in templates; the labels, questions and notices of
            // the built-in actions in code.
            for opener in [
                "__(\"",
                "trans_choice(\"",
                "Action::new(\"",
                ".confirm(\"",
                "Done::notice(\"",
                "Notice::new(\"",
            ] {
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
