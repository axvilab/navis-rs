//! A table's columns as the fields of an input struct: what type each takes and which rules the
//! table itself sets.

use laravel::ErrorContext;
use laravel::db::Driver;

use super::names;

/// What a table says of one of its columns.
#[derive(Clone, Debug, Default)]
pub(super) struct Column {
    pub name: String,
    /// The type in the database's own words: `character varying(80)`, `bigint unsigned`.
    pub type_name: String,
    pub nullable: bool,
    /// The database fills it in when a new row leaves it out.
    pub has_default: bool,
    /// A unique index covers it alone.
    pub unique: bool,
    /// The table and the column it is a key of.
    pub references: Option<(String, String)>,
}

/// A line of the input struct.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Line {
    Field(Field),
    /// A column the form can't take as it is, left for the application to write.
    LeftOut {
        name: String,
        note: String,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Field {
    /// As Rust writes it: `r#type` for a column `type`.
    pub name: String,
    /// `Option<Timestamp>`.
    pub kind: String,
    /// What the file imports for the type: `laravel::time::Timestamp`.
    pub imports: Vec<&'static str>,
    /// What goes in `#[validate(..)]`, in order.
    pub rules: Vec<String>,
    /// No two records share its value. Not among the `rules`: a record being changed has the
    /// value already, and only the request says which record that is.
    pub unique: bool,
}

/// A table as the form of its records sees it.
pub(super) struct Table {
    pub driver: Driver,
    /// The type of the key, in the database's words; empty when several columns make it.
    pub key: String,
    /// The columns a form may write, in the table's order: all but the key and the times the
    /// framework keeps itself.
    pub columns: Vec<Column>,
}

impl Table {
    /// The lines of the input struct.
    pub fn lines(&self) -> Vec<Line> {
        self.columns.iter().map(|column| line(self.driver, column)).collect()
    }

    /// The Rust type of the key, and what the file imports for it.
    pub fn key(&self) -> (&'static str, Option<&'static str>) {
        Kind::of(self.driver, &self.key).map_or(("i64", None), |kind| kind.rust())
    }
}

/// The table called `table`, or none when the database has no such table.
pub(super) async fn read(table: &str) -> laravel::Result<Option<Table>> {
    let connection = laravel::db::default_connection()?;
    let reading = || format!("couldn't read the table `{table}`");
    let found = connection.schema().columns(table).await.with_context(reading)?;
    if found.is_empty() {
        return Ok(None);
    }
    let indexes = connection.schema().indexes(table).await.with_context(reading)?;
    let keys = connection.schema().foreign_keys(table).await.with_context(reading)?;
    let alone = |columns: &[String], name: &str| matches!(columns, [only] if only == name);
    let is_key = |name: &str| indexes.iter().any(|index| index.primary && alone(&index.columns, name));
    let key = found.iter().find(|column| is_key(&column.name));
    let key = key.map(|key| key.type_name.clone()).unwrap_or_default();
    let columns = found
        .into_iter()
        .filter(|column| !["created_at", "updated_at", "deleted_at", "remember_token"].contains(&column.name.as_str()))
        .filter(|column| !is_key(&column.name))
        .map(|column| Column {
            nullable: column.nullable,
            has_default: column.default.is_some(),
            unique: indexes
                .iter()
                .any(|index| index.unique && alone(&index.columns, &column.name)),
            references: keys
                .iter()
                .find(|key| alone(&key.columns, &column.name))
                .and_then(|key| Some((key.foreign_table.clone(), key.foreign_columns.first()?.clone()))),
            name: column.name,
            type_name: column.type_name,
        })
        .collect();
    Ok(Some(Table {
        driver: connection.driver(),
        key,
        columns,
    }))
}

/// The line of `column` in the input struct.
fn line(driver: Driver, column: &Column) -> Line {
    let Column { name, type_name, .. } = column;
    let left_out = |why: &str| {
        // Without it the database refuses a new row, so the note says so.
        let needed = if column.nullable || column.has_default {
            ""
        } else {
            "; a new record needs it"
        };
        Line::LeftOut {
            name: name.clone(),
            note: format!("`{name}` ({type_name}): {why}{needed}."),
        }
    };
    let field = match name.as_str() {
        "self" | "super" | "crate" => None,
        name if names::is_keyword(name) => Some(format!("r#{name}")),
        name if names::is_snake(name) => Some(name.to_owned()),
        _ => None,
    };
    let Some(field) = field else {
        return left_out("not a name a field can have, so add it under the model's own");
    };
    let Some(kind) = Kind::of(driver, type_name) else {
        return left_out("add it with the type your form takes");
    };

    let mut rules = Vec::new();
    let text = matches!(kind, Kind::Text(_) | Kind::Choice(_));
    if name == "password" && text {
        if !column.nullable {
            rules.push("required".to_owned());
        }
        rules.push("password".to_owned());
        let kind = if column.nullable {
            "Option<Password>"
        } else {
            "Password"
        };
        return Line::Field(Field {
            name: field,
            // Left empty on the edit form it isn't sent, and the password stays.
            kind: format!("Sometimes<{kind}>"),
            imports: vec!["laravel::hash::Password", "laravel::validation::Sometimes"],
            rules,
            unique: false,
        });
    }
    if text && !column.nullable {
        rules.push("required".to_owned());
    }
    match &kind {
        Kind::Text(Some(length)) => rules.push(format!("max_length({length})")),
        Kind::Choice(values) => {
            let values: Vec<String> = values.iter().map(|value| format!("{value:?}")).collect();
            rules.push(format!("one_of([{}])", values.join(", ")));
        }
        Kind::Whole { unsigned: true, .. } if column.references.is_none() => rules.push("min_value(0)".to_owned()),
        _ => {}
    }
    if let Some((table, key)) = &column.references {
        rules.push(format!("exists({table:?}, {key:?})"));
    }
    let (kind, import) = kind.rust();
    Line::Field(Field {
        name: field,
        kind: if column.nullable {
            format!("Option<{kind}>")
        } else {
            kind.to_owned()
        },
        imports: import.into_iter().collect(),
        rules,
        unique: column.unique,
    })
}

/// What a column holds.
#[derive(Debug, PartialEq, Eq)]
enum Kind {
    /// Text of at most so many characters.
    Text(Option<u32>),
    /// One of these words.
    Choice(Vec<String>),
    /// A whole number, of the Rust type that holds it.
    Whole { kind: &'static str, unsigned: bool },
    /// Anything else, by its Rust type and what the file imports for it.
    Other(&'static str, Option<&'static str>),
}

impl Kind {
    /// What a type in the database's words is, as the framework's models read it: `None` for one
    /// with no field of its own, such as `json`.
    fn of(driver: Driver, type_name: &str) -> Option<Self> {
        let lower = type_name.trim().to_ascii_lowercase();
        // `varchar(80)`, `decimal(10, 2) unsigned`, `timestamp(6) without time zone`.
        let (base, size, rest) = match lower.split_once('(') {
            Some((base, rest)) => {
                let (size, rest) = rest.rsplit_once(')')?;
                (base.trim(), Some(size.trim()), rest.trim())
            }
            None => match lower.split_once(' ') {
                Some((base, "unsigned")) => (base, None, "unsigned"),
                _ => (lower.as_str(), None, ""),
            },
        };
        let mysql = matches!(driver, Driver::MySql | Driver::MariaDb);
        let sqlite = driver == Driver::Sqlite;
        let length = || size.and_then(|size| size.parse().ok());
        let whole = |kind| Self::Whole {
            // SQLite says `integer` of every size.
            kind: if sqlite { "i64" } else { kind },
            unsigned: rest == "unsigned",
        };
        let other = |kind, import| Self::Other(kind, Some(import));
        Some(match base {
            // As the framework's migrations write these two on MySQL.
            "char" if mysql && size == Some("36") => other("Uuid", "laravel::str::Uuid"),
            "char" if mysql && size == Some("26") => other("Ulid", "laravel::str::Ulid"),
            "varchar" | "character varying" | "char" | "character" | "bpchar" | "nvarchar" | "nchar" => {
                Self::Text(length())
            }
            "text" | "tinytext" | "mediumtext" | "longtext" | "clob" | "citext" => Self::Text(None),
            // The words keep their case, which `lower` lost.
            "enum" => Self::Choice(words(type_name)),
            "tinyint" if size == Some("1") => Self::Other("bool", None),
            "boolean" | "bool" => Self::Other("bool", None),
            "tinyint" => whole("i8"),
            "smallint" | "int2" => whole("i16"),
            "mediumint" | "int" | "integer" | "int4" => whole("i32"),
            "bigint" | "int8" => whole("i64"),
            "year" => Self::Other("i32", None),
            "real" | "float4" | "float" if !sqlite => Self::Other("f32", None),
            "real" | "float" | "double" | "double precision" | "float8" => Self::Other("f64", None),
            "decimal" | "numeric" => other("Decimal", "laravel::numeric::Decimal"),
            "date" => other("Date", "laravel::time::civil::Date"),
            "time" | "time without time zone" | "time with time zone" => other("Time", "laravel::time::civil::Time"),
            "datetime" | "timestamp" | "timestamp without time zone" | "timestamp with time zone" => {
                other("Timestamp", "laravel::time::Timestamp")
            }
            "uuid" => other("Uuid", "laravel::str::Uuid"),
            _ => return None,
        })
    }

    /// The Rust type and what the file imports for it.
    fn rust(&self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Text(_) | Self::Choice(_) => ("String", None),
            Self::Whole { kind, .. } => (kind, None),
            Self::Other(kind, import) => (kind, *import),
        }
    }
}

/// The words of MySQL's `enum('draft','it''s out')`.
fn words(type_name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut letters = type_name.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '\'' {
            continue;
        }
        let mut word = String::new();
        while let Some(letter) = letters.next() {
            // A quote inside a word is doubled; a single one ends it.
            if letter == '\'' && letters.next_if_eq(&'\'').is_none() {
                break;
            }
            word.push(letter);
        }
        words.push(word);
    }
    words
}

#[cfg(test)]
mod tests {
    use laravel::db::Driver;

    use super::{Column, Line, line};

    /// A column `name` of this type that takes no NULL.
    fn column(name: &str, type_name: &str) -> Column {
        Column {
            name: name.into(),
            type_name: type_name.into(),
            ..Column::default()
        }
    }

    /// The field as it stands in the file: its rules, then its type.
    fn written(driver: Driver, column: &Column) -> String {
        match line(driver, column) {
            Line::Field(field) => {
                let rules = field.rules.join(", ");
                format!("[{rules}] {}: {}", field.name, field.kind)
            }
            Line::LeftOut { note, .. } => format!("// {note}"),
        }
    }

    #[track_caller]
    fn assert_types(driver: Driver, types: &[(&str, &str)]) {
        for (type_name, expected) in types {
            let written = written(driver, &column("it", type_name));
            let (rules, kind) = written.split_once(" it: ").unwrap_or(("", &written));
            assert_eq!(format!("{rules} {kind}"), *expected, "{type_name}");
        }
    }

    #[test]
    fn postgres_types() {
        assert_types(
            Driver::Postgres,
            &[
                ("character varying(80)", "[required, max_length(80)] String"),
                ("character varying", "[required] String"),
                ("character(2)", "[required, max_length(2)] String"),
                ("text", "[required] String"),
                ("smallint", "[] i16"),
                ("integer", "[] i32"),
                ("bigint", "[] i64"),
                ("real", "[] f32"),
                ("double precision", "[] f64"),
                ("numeric(10,2)", "[] Decimal"),
                ("numeric", "[] Decimal"),
                ("boolean", "[] bool"),
                ("date", "[] Date"),
                ("time(6) without time zone", "[] Time"),
                ("time without time zone", "[] Time"),
                ("time(0) with time zone", "[] Time"),
                ("timestamp(6) without time zone", "[] Timestamp"),
                ("timestamp with time zone", "[] Timestamp"),
                ("uuid", "[] Uuid"),
            ],
        );
    }

    #[test]
    fn mysql_types() {
        assert_types(
            Driver::MySql,
            &[
                ("varchar(255)", "[required, max_length(255)] String"),
                ("char(2)", "[required, max_length(2)] String"),
                ("char(36)", "[] Uuid"),
                ("char(26)", "[] Ulid"),
                ("longtext", "[required] String"),
                (
                    "enum('draft','It''s out, (now)')",
                    "[required, one_of([\"draft\", \"It's out, (now)\"])] String",
                ),
                ("tinyint(1)", "[] bool"),
                ("tinyint", "[] i8"),
                ("smallint", "[] i16"),
                ("mediumint", "[] i32"),
                ("int", "[] i32"),
                ("int unsigned", "[min_value(0)] i32"),
                ("int(10) unsigned", "[min_value(0)] i32"),
                ("bigint unsigned", "[min_value(0)] i64"),
                ("float", "[] f32"),
                ("double", "[] f64"),
                ("decimal(10,2)", "[] Decimal"),
                ("date", "[] Date"),
                ("time(6)", "[] Time"),
                ("datetime(6)", "[] Timestamp"),
                ("timestamp", "[] Timestamp"),
                ("year", "[] i32"),
            ],
        );
    }

    #[test]
    fn sqlite_types() {
        assert_types(
            Driver::Sqlite,
            &[
                ("varchar", "[required] String"),
                ("VARCHAR(40)", "[required, max_length(40)] String"),
                ("text", "[required] String"),
                ("integer", "[] i64"),
                ("INT", "[] i64"),
                ("tinyint(1)", "[] bool"),
                ("float", "[] f64"),
                ("real", "[] f64"),
                ("double", "[] f64"),
                ("numeric", "[] Decimal"),
                ("date", "[] Date"),
                ("time", "[] Time"),
                ("datetime", "[] Timestamp"),
            ],
        );
    }

    #[test]
    fn a_type_without_a_field_is_left_as_a_comment() {
        for type_name in [
            "jsonb",
            "json",
            "bytea",
            "geometry",
            "vector(3)",
            "integer[]",
            "inet",
            "",
            "set('a','b')",
        ] {
            assert_eq!(
                written(Driver::Postgres, &column("extra", type_name)),
                format!("// `extra` ({type_name}): add it with the type your form takes; a new record needs it.")
            );
        }
        for optional in [
            Column {
                nullable: true,
                ..column("extra", "json")
            },
            Column {
                has_default: true,
                ..column("extra", "json")
            },
        ] {
            assert_eq!(
                written(Driver::MySql, &optional),
                "// `extra` (json): add it with the type your form takes."
            );
        }
    }

    #[test]
    fn the_table_sets_the_rules() {
        let name = column("name", "varchar(80)");
        assert_eq!(written(Driver::MySql, &name), "[required, max_length(80)] name: String");
        let nickname = Column { nullable: true, ..name };
        assert_eq!(
            written(Driver::MySql, &nickname),
            "[max_length(80)] name: Option<String>"
        );
        let author = Column {
            references: Some(("users".into(), "id".into())),
            ..column("author_id", "bigint unsigned")
        };
        assert_eq!(
            written(Driver::MySql, &author),
            "[exists(\"users\", \"id\")] author_id: i64"
        );
    }

    #[test]
    fn a_password_stays_when_the_edit_form_leaves_it_empty() {
        let password = column("password", "varchar(255)");
        assert_eq!(
            written(Driver::MySql, &password),
            "[required, password] password: Sometimes<Password>"
        );
        let optional = Column {
            nullable: true,
            ..password
        };
        assert_eq!(
            written(Driver::MySql, &optional),
            "[password] password: Sometimes<Option<Password>>"
        );
    }

    #[test]
    fn a_column_named_by_a_word_of_rust_is_a_raw_name() {
        assert_eq!(written(Driver::Sqlite, &column("type", "integer")), "[] r#type: i64");
        for name in ["self", "firstName", "2fa", "first name"] {
            let written = written(Driver::Sqlite, &column(name, "integer"));
            assert!(
                written.starts_with("// ") && written.contains("not a name"),
                "{written}"
            );
        }
    }
}
