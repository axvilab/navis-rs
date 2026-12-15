//! `navis:resource`: writes a resource of a model, with the input struct its table asks for.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use laravel::console::{Console, clap};
use laravel::container::Inject;

use super::columns::{self, Field, Line, Table};
use super::names::{self, ResourceNames};
use super::refuse;
use super::source::{self, Source};
use crate::panel::State;

/// Write a resource of the panel for a model.
///
/// The form's fields and rules come from the model's table. Nothing that exists is changed: the
/// command writes one new file and prints the lines that add it to the application.
#[derive(clap::Parser)]
#[command(name = "navis:resource")]
pub(super) struct MakeResource {
    /// The model, such as `Post` or `order line`. Asked for when left out.
    model: Option<String>,
    /// The folder for the file, or the file itself, under `src`. `src/admin` by default.
    #[arg(long, value_name = "PATH")]
    path: Option<PathBuf>,
    /// The model's table, when it isn't the model's name in many: `posts` for `Post`.
    #[arg(long, value_name = "TABLE")]
    table: Option<String>,
}

#[laravel::console::command]
impl MakeResource {
    async fn handle(self, state: Inject<State>, console: &mut Console) -> laravel::Result<u8> {
        let typed = match self.model {
            Some(model) => model,
            None => {
                console
                    .ask("Which model is the resource for?")
                    .placeholder("Post")
                    .required(true)
                    .validate(|model: &String| ResourceNames::of(model, |_| true).map(drop))
                    .await?
            }
        };
        let base = laravel::config().app.base_path.clone();
        let planned = ResourceNames::of(&typed, |name| source::declares(&base, name)).and_then(|names| {
            let source = Source::new(&base, self.path.as_deref(), &names.module)?;
            super::check_address(&state, &names.address())?;
            Ok((names, source))
        });
        let (names, source) = match planned {
            Ok(planned) => planned,
            Err(why) => return Ok(refuse(console, &why)),
        };

        let table = self.table.as_deref().unwrap_or(&names.table);
        let found = columns::read(table).await?;
        if found.is_none() && self.table.is_some() {
            return Ok(refuse(console, &format!("there is no table `{table}`")));
        }
        if let Err(why) = source.write(&contents(&names, found.as_ref())) {
            return Ok(refuse(console, &why));
        }

        console.success(format!(
            "Resource `{}` of the model `{}` created at `{}`.",
            names.resource,
            names.model,
            source.shown()
        ));
        if found.is_none() {
            console.warn(format!(
                "There is no table `{table}` yet, so the resource has no form. Once it is migrated, delete the file and run this again, or write the input struct by hand."
            ));
        }
        let left_out: Vec<String> = found
            .iter()
            .flat_map(Table::lines)
            .filter_map(|line| match line {
                Line::LeftOut { name, .. } => Some(format!("`{name}`")),
                Line::Field(_) => None,
            })
            .collect();
        if !left_out.is_empty() {
            console.info(format!("Left for you to write: {}.", left_out.join(", ")));
        }
        super::print_lines(console, &source);
        Ok(0)
    }
}

/// The resource's file, as `rustfmt` leaves it.
fn contents(names: &ResourceNames, table: Option<&Table>) -> String {
    let model = names.model_path();
    let resource = &names.resource;
    let lines = table.map(Table::lines).unwrap_or_default();
    let fields: Vec<&Field> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Field(field) => Some(field),
            Line::LeftOut { .. } => None,
        })
        .collect();

    let mut imports: Vec<&str> = fields.iter().flat_map(|field| field.imports.clone()).collect();
    let mut input = String::new();
    let mut attribute = "#[navis::resource]".to_owned();
    if let Some(table) = table.filter(|_| !fields.is_empty()) {
        let name = format!("Store{}", names.model);
        let unique: Vec<&Field> = fields.iter().filter(|field| field.unique).copied().collect();
        // A unique value asks the request which record is changed, so the rules of such an input
        // say who may send it too.
        let anyone = if unique.is_empty() { "#[validate(anyone)]\n" } else { "" };
        input = format!(
            "#[laravel::input(fills = {model})]\n{anyone}pub struct {name} {{\n{}}}\n\n",
            struct_lines(&lines)
        );
        if !unique.is_empty() {
            let (key, import) = table.key();
            imports.extend(import);
            imports.extend(UNIQUE_IMPORTS);
            input.push_str(&unique_rules(&name, &model, key, &unique));
        }
        attribute = format!("#[navis::resource(input = {name})]");
    }
    let module = match model.split_once("::") {
        Some((module, _)) => module.to_owned(),
        None => format!("models::{model}"),
    };
    // The address made from the name is one of the panel's own pages.
    let slug = if names::is_reserved(&names.slug) {
        format!("    const SLUG: Option<&'static str> = Some({:?});\n", names.address())
    } else {
        String::new()
    };
    format!(
        "{}use navis::Resource;

use crate::{module};

{input}pub struct {resource};

{attribute}
impl Resource for {resource} {{
    type Model = {model};
{slug}}}
",
        use_lines(&imports)
    )
}

/// The fields of the input struct, each under its rules, and the columns left out.
fn struct_lines(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|line| match line {
            Line::Field(field) => format!("{}    pub {}: {},\n", rules(&field.rules), field.name, field.kind),
            Line::LeftOut { note, .. } => format!("    // {note}\n"),
        })
        .collect()
}

/// What the rules of unique values take.
const UNIQUE_IMPORTS: [&str; 5] = [
    "laravel::http::Request",
    "laravel::validation::DatabaseRules",
    "laravel::validation::Rule",
    "laravel::validation::Rules",
    "laravel::validation::ValidatesRequest",
];

/// The rules that keep the values of `fields` unique. `unique(.., ignore = route("key"))` on the
/// field would do for an edit form alone: a new record's address has no key.
fn unique_rules(input: &str, model: &str, key: &str, fields: &[&Field]) -> String {
    let calls: Vec<(String, String)> = fields
        .iter()
        .enumerate()
        .map(|(at, field)| {
            // A text key is moved by its last use.
            let key = if key == "String" && at + 1 < fields.len() {
                "key.clone()"
            } else {
                "key"
            };
            (
                format!("{:?}", field.name.trim_start_matches("r#")),
                format!("[Rule::unique({model}::{}).ignore({key})]", field.name),
            )
        })
        .collect();
    let rules = match calls.as_slice() {
        [(name, rule)] => format!("rules{}", field_call(name, rule, "        ")),
        calls => {
            let calls: String = calls
                .iter()
                .map(|(name, rule)| format!("\n            {}", field_call(name, rule, "            ")))
                .collect();
            format!("rules{calls}")
        }
    };
    format!(
        "impl ValidatesRequest for {input} {{
    async fn authorize(_request: &Request) -> laravel::Result<bool> {{
        Ok(true)
    }}

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {{
        // The record being changed keeps its own value; a new one has no key.
        let key: Option<{key}> = request.route_as(\"key\")?;
        Ok({rules})
    }}
}}

"
    )
}

/// `.field("slug", [..])`, its arguments on lines of their own when they are long: `rustfmt`
/// keeps those of a call to 60 letters.
fn field_call(name: &str, rule: &str, indent: &str) -> String {
    if name.len() + ", ".len() + rule.len() <= 60 {
        format!(".field({name}, {rule})")
    } else {
        format!(".field(\n{indent}    {name},\n{indent}    {rule},\n{indent})")
    }
}

/// The `use` lines of `imports`, those of one module together.
fn use_lines(imports: &[&str]) -> String {
    let mut modules: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (module, name) in imports.iter().filter_map(|import| import.rsplit_once("::")) {
        modules.entry(module).or_default().insert(name);
    }
    modules
        .into_iter()
        .map(|(module, names)| {
            let names: Vec<&str> = names.into_iter().collect();
            match names.as_slice() {
                [name] => format!("use {module}::{name};\n"),
                names => format!("use {module}::{{{}}};\n", names.join(", ")),
            }
        })
        .collect()
}

/// A field's `#[validate(..)]`, each rule on a line of its own when they don't fit on one.
fn rules(rules: &[String]) -> String {
    if rules.is_empty() {
        return String::new();
    }
    let line = format!("    #[validate({})]\n", rules.join(", "));
    if line.trim_end().chars().count() <= super::WIDTH {
        return line;
    }
    format!("    #[validate(\n        {}\n    )]\n", rules.join(",\n        "))
}

#[cfg(test)]
mod tests {
    use laravel::db::Driver;

    use super::contents;
    use crate::commands::columns::{Column, Table};
    use crate::commands::names::ResourceNames;

    fn file(model: &str, columns: &[Column]) -> String {
        let table = Table {
            driver: Driver::MySql,
            key: "bigint unsigned".into(),
            columns: columns.to_vec(),
        };
        contents(&ResourceNames::of(model, |_| false).unwrap(), Some(&table))
    }

    fn column(name: &str, type_name: &str) -> Column {
        Column {
            name: name.into(),
            type_name: type_name.into(),
            ..Column::default()
        }
    }

    #[test]
    fn without_a_table_there_is_no_input() {
        assert_eq!(
            file("order line", &[]),
            "use navis::Resource;

use crate::models::OrderLine;

pub struct OrderLines;

#[navis::resource]
impl Resource for OrderLines {
    type Model = OrderLine;
}
"
        );
        // Nor with a table whose every column is the application's to write.
        assert_eq!(file("order line", &[column("meta", "json")]), file("order line", &[]));
    }

    #[test]
    fn a_resource_at_an_address_of_the_panel_gets_another() {
        let file = file("Component", &[]);
        assert!(
            file.contains(
                "    type Model = Component;\n    const SLUG: Option<&'static str> = Some(\"component-list\");\n}"
            ),
            "{file}"
        );
    }

    #[test]
    fn a_model_called_as_its_resource_is_named_through_its_module() {
        assert_eq!(
            file("News", &[column("title", "varchar(80)")]),
            "use navis::Resource;

use crate::models;

#[laravel::input(fills = models::News)]
#[validate(anyone)]
pub struct StoreNews {
    #[validate(required, max_length(80))]
    pub title: String,
}

pub struct News;

#[navis::resource(input = StoreNews)]
impl Resource for News {
    type Model = models::News;
}
"
        );
    }

    #[test]
    fn a_unique_value_is_checked_against_the_other_records() {
        let unique = |name: &str| Column {
            unique: true,
            ..column(name, "varchar(80)")
        };
        let one = file("Vessel", &[unique("flag")]);
        assert!(
            one.contains("\n        Ok(rules.field(\"flag\", [Rule::unique(Vessel::flag).ignore(key)]))\n"),
            "{one}"
        );
        assert!(one.contains("#[laravel::input(fills = Vessel)]\npub struct StoreVessel {"));

        let long = file("Vessel", &[unique("registration_number")]);
        assert!(
            long.contains(
                "
        Ok(rules.field(
            \"registration_number\",
            [Rule::unique(Vessel::registration_number).ignore(key)],
        ))
"
            ),
            "{long}"
        );

        let two = file("Vessel", &[unique("registration_number"), unique("type")]);
        assert!(
            two.contains(
                "
        Ok(rules
            .field(
                \"registration_number\",
                [Rule::unique(Vessel::registration_number).ignore(key)],
            )
            .field(\"type\", [Rule::unique(Vessel::r#type).ignore(key)]))
"
            ),
            "{two}"
        );
    }

    #[test]
    fn a_text_key_is_used_for_each_unique_value() {
        let unique = |name: &str| Column {
            unique: true,
            ..column(name, "varchar")
        };
        let table = Table {
            driver: Driver::Sqlite,
            key: "varchar".into(),
            columns: vec![unique("flag"), unique("code")],
        };
        let file = contents(&ResourceNames::of("Vessel", |_| false).unwrap(), Some(&table));
        assert!(file.contains("let key: Option<String> = "), "{file}");
        assert!(file.contains("(Vessel::flag).ignore(key.clone())]"), "{file}");
        assert!(file.contains("(Vessel::code).ignore(key)]"), "{file}");
    }

    #[test]
    fn rules_that_dont_fit_stand_each_on_its_line() {
        let long = Column {
            references: Some(("international_registration_numbers_of_ships".into(), "number".into())),
            ..column("number", "varchar(120)")
        };
        let file = file("Vessel", &[long]);
        assert!(
            file.contains(
                "    #[validate(
        required,
        max_length(120),
        exists(\"international_registration_numbers_of_ships\", \"number\")
    )]
    pub number: String,
"
            ),
            "{file}"
        );
    }
}
