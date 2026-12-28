//! The names the commands write into code, from what was typed.

use laravel::str::Str;

/// The words of Rust that can't name a module or a function.
const KEYWORDS: [&str; 51] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "do", "dyn", "else",
    "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro", "match", "mod",
    "move", "mut", "override", "priv", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true",
    "try", "type", "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// The addresses under the panel's path that are its own, as `navis-macros` keeps them: a page or
/// a resource at one doesn't compile. A test holds this list to that one.
const RESERVED: [&str; 15] = [
    "login",
    "logout",
    "forgot-password",
    "reset-password",
    "two-factor-challenge",
    "verify-email",
    "profile",
    "language",
    "theme",
    "density",
    "markdown",
    "components",
    "columns",
    "pick",
    "related",
];

/// The longest name of a page, which is also its entry in the menu.
const LONGEST_PAGE: usize = 40;

/// The names a resource's file takes from elsewhere, so a model called the same is written
/// `models::Resource` there.
const IMPORTED: [&str; 17] = [
    "DatabaseRules",
    "Date",
    "Decimal",
    "Option",
    "Password",
    "Request",
    "Resource",
    "Rule",
    "Rules",
    "Sometimes",
    "String",
    "Time",
    "Timestamp",
    "Ulid",
    "Uuid",
    "ValidatesRequest",
    "Vec",
];

/// The names a plugin's file takes from elsewhere, which its type can't have.
const PLUGIN_IMPORTS: [&str; 7] = [
    "Extension",
    "Page",
    "PageContext",
    "PanelUser",
    "Plugin",
    "ServiceProvider",
    "Text",
];

pub(super) fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
}

pub(super) fn is_reserved(slug: &str) -> bool {
    RESERVED.contains(&slug)
}

/// Whether `name` can be a module, a function or a field as it stands: `order_lines`.
pub(super) fn is_snake(name: &str) -> bool {
    name.starts_with(|ch: char| ch.is_ascii_lowercase())
        && name
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

/// A typed name as a type's: `order line`, `order-line` and `OrderLine` are `OrderLine`.
fn studly(typed: &str) -> Result<String, String> {
    let typed = typed.trim();
    let letters = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | ' ');
    if !typed.starts_with(|ch: char| ch.is_ascii_alphabetic()) || !typed.chars().all(letters) {
        return Err(format!(
            "`{typed}` can't be a name: it begins with a letter and has only English letters, digits, spaces, `-` and `_`"
        ));
    }
    Ok(typed.studly())
}

/// What a resource of one model is called.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ResourceNames {
    /// The model: `OrderLine`.
    pub model: String,
    /// The resource: `OrderLines`.
    pub resource: String,
    /// Its module, and so its file: `order_lines`.
    pub module: String,
    /// The address `#[navis::resource]` makes from its name: `order-lines`.
    pub slug: String,
    /// The table the framework reads the model from: `order_lines`.
    pub table: String,
}

impl ResourceNames {
    /// From the model's name, typed in one or many: `Post`, `posts`, `order line`. A name that
    /// `exists` in the application's code is taken as it is: `Media` isn't many of `Medium` there.
    pub fn of(typed: &str, exists: impl Fn(&str) -> bool) -> Result<Self, String> {
        let typed = studly(typed)?;
        let model = if exists(&typed) { typed } else { typed.singular() };
        if model == "Self" {
            return Err("`Self` is a word of Rust, so no model has that name".to_owned());
        }
        let resource = model.plural();
        Ok(Self {
            module: resource.snake(),
            slug: resource.kebab(),
            table: model.snake().plural(),
            model,
            resource,
        })
    }

    /// The resource's address: the one made from its name, or, where that is a page of the
    /// panel's own, `component-list`.
    pub fn address(&self) -> String {
        if is_reserved(&self.slug) {
            format!("{}-list", self.model.kebab())
        } else {
            self.slug.clone()
        }
    }

    /// The model as the file names it: through its module when the resource, or something the
    /// file imports, has the same name.
    pub fn model_path(&self) -> String {
        if self.model == self.resource || IMPORTED.contains(&self.model.as_str()) {
            format!("models::{}", self.model)
        } else {
            self.model.clone()
        }
    }
}

/// A page's function, and so its module and its file: `Sales report` is `sales_report`.
pub(super) fn page(typed: &str) -> Result<String, String> {
    let name = studly(typed)?.snake();
    if name.len() > LONGEST_PAGE {
        return Err(format!(
            "`{name}` is longer than {LONGEST_PAGE} letters: give the page a shorter name, and the whole of it in `Page::new(..)`"
        ));
    }
    if is_keyword(&name) {
        return Err(format!(
            "`{name}` is a word of Rust, so a page's function can't have that name; call it `{name}_page`, say, and give it a `label`"
        ));
    }
    Ok(name)
}

/// A plugin's first page, from which its type and its crate are named: `Activity log` and
/// `navis-activity-log` are `activity_log`.
pub(super) fn plugin(typed: &str) -> Result<String, String> {
    let name = page(typed)?;
    let name = name.strip_prefix("navis_").unwrap_or(&name);
    if is_keyword(name) || PLUGIN_IMPORTS.contains(&name.studly().as_str()) {
        return Err(format!(
            "`{}` already means something in a plugin's code; give it a longer name, such as `{name} log`",
            name.studly()
        ));
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{ResourceNames, is_keyword, page, plugin};

    #[track_caller]
    fn assert_names(typed: &str, [model, resource, module, slug, table]: [&str; 5]) {
        let names = ResourceNames::of(typed, |_| false).unwrap();
        let expected = ResourceNames {
            model: model.into(),
            resource: resource.into(),
            module: module.into(),
            slug: slug.into(),
            table: table.into(),
        };
        assert_eq!(names, expected, "{typed}");
    }

    #[test]
    fn a_model_is_named_in_one_or_many_and_in_any_case() {
        for typed in ["Post", "post", "posts", "Posts", " Post "] {
            assert_names(typed, ["Post", "Posts", "posts", "posts", "posts"]);
        }
        for typed in [
            "OrderLine",
            "order line",
            "order-lines",
            "order_lines",
            "OrderLines",
            "Order Line",
        ] {
            assert_names(
                typed,
                ["OrderLine", "OrderLines", "order_lines", "order-lines", "order_lines"],
            );
        }
        assert_names(
            "Category",
            ["Category", "Categories", "categories", "categories", "categories"],
        );
        assert_names("people", ["Person", "People", "people", "people", "people"]);
        assert_names(
            "Address",
            ["Address", "Addresses", "addresses", "addresses", "addresses"],
        );
        assert_names("Status", ["Status", "Statuses", "statuses", "statuses", "statuses"]);
        // A word of Rust is fine where its plural isn't one.
        assert_names("type", ["Type", "Types", "types", "types", "types"]);
    }

    #[test]
    fn a_model_called_as_its_resource_or_an_import_goes_by_its_module() {
        assert_names("News", ["News", "News", "news", "news", "news"]);
        for (typed, path) in [
            ("News", "models::News"),
            ("Resource", "models::Resource"),
            ("Date", "models::Date"),
            ("Post", "Post"),
        ] {
            assert_eq!(ResourceNames::of(typed, |_| false).unwrap().model_path(), path);
        }
    }

    #[test]
    fn a_model_the_code_has_keeps_its_name() {
        assert_eq!(ResourceNames::of("media", |_| false).unwrap().model, "Medium");
        let names = ResourceNames::of("media", |name| name == "Media").unwrap();
        assert_eq!(
            (names.model.as_str(), names.model_path().as_str()),
            ("Media", "models::Media")
        );
    }

    /// A new resource looks for the table the framework reads its model from.
    #[test]
    fn a_table_is_named_as_the_framework_names_it() {
        use laravel::model::{Model, model};

        #[model]
        struct Feedback {
            id: i64,
        }
        #[model]
        struct Medium {
            id: i64,
        }
        #[model]
        struct Schema {
            id: i64,
        }
        #[model]
        struct CameraLens {
            id: i64,
        }
        #[model]
        struct Data {
            id: i64,
        }
        #[model]
        struct OrderLine {
            id: i64,
        }
        for (model, table) in [
            ("Feedback", Feedback::META.table),
            ("Medium", Medium::META.table),
            ("Schema", Schema::META.table),
            ("CameraLens", CameraLens::META.table),
            ("Data", Data::META.table),
            ("OrderLine", OrderLine::META.table),
        ] {
            let names = ResourceNames::of(model, |_| false).unwrap();
            assert_eq!((names.model.as_str(), names.table.as_str()), (model, table));
        }
    }

    #[test]
    fn what_cant_be_a_name_is_refused() {
        for typed in ["", " ", "2nd", "blog::Post", "admin/post", "Стаття", "post;", "_post"] {
            let error = ResourceNames::of(typed, |_| false).unwrap_err();
            assert!(error.contains("can't be a name"), "{typed}: {error}");
            assert!(page(typed).is_err(), "{typed}");
        }
        assert!(
            ResourceNames::of("self", |_| false)
                .unwrap_err()
                .contains("word of Rust")
        );
    }

    #[test]
    fn a_page_is_called_as_its_function() {
        for typed in ["Sales report", "sales-report", "SalesReport", "sales_report"] {
            assert_eq!(page(typed).unwrap(), "sales_report");
        }
        assert_eq!(page("Reports").unwrap(), "reports");
        for typed in ["Match", "type", "Move"] {
            assert!(page(typed).unwrap_err().contains("word of Rust"), "{typed}");
        }
        assert!(page(&"a".repeat(41)).unwrap_err().contains("shorter name"));
        assert!(is_keyword("type") && !is_keyword("types"));
    }

    #[test]
    fn a_plugin_is_called_with_or_without_navis() {
        for typed in ["Activity log", "activity-log", "navis-activity-log", "NavisActivityLog"] {
            assert_eq!(plugin(typed).unwrap(), "activity_log", "{typed}");
        }
        assert_eq!(plugin("Navis").unwrap(), "navis");
        for typed in ["Page", "navis-plugin", "navis-move", "a/b"] {
            assert!(plugin(typed).is_err(), "{typed}");
        }
    }
}
