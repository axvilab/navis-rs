//! Blocks that show code and data: Code with its CodeLanguage, and JsonView.

use super::*;

/// The language of a [`Code`] block, for its colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum CodeLanguage {
    /// SQL; its words in any case.
    Sql,
    /// JSON.
    Json,
    /// PHP.
    Php,
    /// Rust.
    Rust,
    /// Go.
    Go,
    /// A shell's commands.
    Shell,
    /// Plain text, in no colours.
    #[default]
    Text,
}

impl CodeLanguage {
    /// Its name, as the box shows it.
    const fn name(self) -> &'static str {
        match self {
            Self::Sql => "SQL",
            Self::Json => "JSON",
            Self::Php => "PHP",
            Self::Rust => "Rust",
            Self::Go => "Go",
            Self::Shell => "Shell",
            Self::Text => "",
        }
    }

    /// The words it keeps for itself.
    const fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Sql => &[
                "add",
                "all",
                "alter",
                "and",
                "as",
                "asc",
                "begin",
                "between",
                "by",
                "case",
                "commit",
                "create",
                "cross",
                "default",
                "delete",
                "desc",
                "distinct",
                "drop",
                "else",
                "end",
                "exists",
                "false",
                "foreign",
                "from",
                "full",
                "group",
                "having",
                "in",
                "index",
                "inner",
                "insert",
                "into",
                "is",
                "join",
                "key",
                "left",
                "like",
                "limit",
                "not",
                "null",
                "offset",
                "on",
                "or",
                "order",
                "outer",
                "primary",
                "references",
                "returning",
                "right",
                "rollback",
                "select",
                "set",
                "table",
                "then",
                "true",
                "union",
                "update",
                "values",
                "when",
                "where",
                "with",
            ],
            Self::Json => &["true", "false", "null"],
            Self::Php => &[
                "abstract",
                "and",
                "array",
                "as",
                "break",
                "case",
                "catch",
                "class",
                "clone",
                "const",
                "continue",
                "declare",
                "default",
                "do",
                "echo",
                "else",
                "elseif",
                "empty",
                "enum",
                "extends",
                "false",
                "final",
                "finally",
                "fn",
                "for",
                "foreach",
                "function",
                "global",
                "if",
                "implements",
                "include",
                "instanceof",
                "interface",
                "isset",
                "match",
                "namespace",
                "new",
                "null",
                "or",
                "parent",
                "private",
                "protected",
                "public",
                "readonly",
                "require",
                "return",
                "self",
                "static",
                "switch",
                "throw",
                "trait",
                "true",
                "try",
                "use",
                "var",
                "while",
                "yield",
            ],
            Self::Rust => &[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
                "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
                "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
                "where", "while",
            ],
            Self::Go => &[
                "break",
                "case",
                "chan",
                "const",
                "continue",
                "default",
                "defer",
                "else",
                "fallthrough",
                "false",
                "for",
                "func",
                "go",
                "goto",
                "if",
                "import",
                "interface",
                "map",
                "nil",
                "package",
                "range",
                "return",
                "select",
                "struct",
                "switch",
                "true",
                "type",
                "var",
            ],
            Self::Shell => &[
                "case", "cd", "do", "done", "echo", "elif", "else", "esac", "exit", "export", "fi", "for", "function",
                "if", "in", "local", "return", "set", "then", "unset", "until", "while",
            ],
            Self::Text => &[],
        }
    }

    /// How a comment that runs to the end of the line starts.
    const fn line_comments(self) -> &'static [&'static str] {
        match self {
            Self::Sql => &["--"],
            Self::Php => &["//", "#"],
            Self::Rust | Self::Go => &["//"],
            Self::Shell => &["#"],
            Self::Json | Self::Text => &[],
        }
    }

    /// Whether `/* .. */` is a comment.
    const fn block_comments(self) -> bool {
        matches!(self, Self::Sql | Self::Php | Self::Rust | Self::Go)
    }

    /// The marks a string is held between.
    const fn quotes(self) -> &'static [char] {
        match self {
            Self::Sql | Self::Php | Self::Shell => &['\'', '"'],
            Self::Json | Self::Rust => &['"'],
            Self::Go => &['"', '`'],
            Self::Text => &[],
        }
    }
}

/// Code in a box of its own, in a fixed-width font and coloured by its language, the way it
/// was written:
///
/// ```ignore
/// Code::new("select * from orders where paid_at is null")
///     .language(CodeLanguage::Sql)
///     .copyable()
/// ```
///
/// The colours are worked out by the panel as it draws the page, with no script. A line longer
/// than the box scrolls inside it.
#[derive(Clone, Debug)]
#[must_use]
pub struct Code(pub(super) Block);

impl Code {
    /// The code `code`, as plain text until [`language`](Self::language) says what it is.
    pub fn new(code: impl Into<String>) -> Self {
        let mut block = Block::new("code");
        block.set("code", code.into());
        Self(block).language(CodeLanguage::Text)
    }

    /// What language it is in, for its colours and the name on its box.
    pub fn language(mut self, language: CodeLanguage) -> Self {
        let code = self.0.props.get("code").and_then(Value::as_str).unwrap_or_default();
        let tokens = tokens(code, language);
        self.0.set("language", language.name());
        self.0.hold("tokens", &tokens);
        self
    }

    /// A button on its box that copies the code.
    pub fn copyable(mut self) -> Self {
        self.0.set("copyable", true);
        self
    }
}

/// A piece of code, with what it is: a keyword, a string, a number, a comment, a key of JSON,
/// or nothing to colour.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Token {
    #[serde(skip_serializing_if = "str::is_empty")]
    kind: &'static str,
    text: String,
}

/// `code` cut into the pieces its colours are drawn by. Plain text and anything left over is a
/// piece of no kind, so the pieces always hold the code whole.
pub(crate) fn tokens(code: &str, language: CodeLanguage) -> Vec<Token> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut push = |kind: &'static str, text: &str| match tokens.last_mut() {
        Some(last) if last.kind == kind => last.text.push_str(text),
        _ => tokens.push(Token {
            kind,
            text: text.to_owned(),
        }),
    };
    if language == CodeLanguage::Text {
        push("", code);
        return tokens;
    }
    let mut rest = code;
    let mut after_word = false;
    while let Some(first) = rest.chars().next() {
        let (kind, length) = if let Some(length) = comment_length(rest, language, after_word) {
            ("comment", length)
        } else if language.quotes().contains(&first) {
            let length = string_length(rest, first, language);
            let key = language == CodeLanguage::Json && rest[length..].trim_start().starts_with(':');
            (if key { "key" } else { "string" }, length)
        } else if first.is_ascii_digit() {
            let length = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_'))
                .unwrap_or(rest.len());
            ("number", length)
        } else if first.is_alphabetic() || first == '_' || first == '$' {
            let length = rest
                .char_indices()
                .skip(1)
                .find(|(_, c)| !(c.is_alphanumeric() || *c == '_'))
                .map_or(rest.len(), |(at, _)| at);
            let word = &rest[..length];
            let keyword = if language == CodeLanguage::Sql {
                language
                    .keywords()
                    .iter()
                    .any(|keyword| keyword.eq_ignore_ascii_case(word))
            } else {
                language.keywords().contains(&word)
            };
            (if keyword { "keyword" } else { "" }, length)
        } else {
            ("", first.len_utf8())
        };
        push(kind, &rest[..length]);
        after_word = !rest[..length].ends_with(char::is_whitespace) && kind != "comment";
        rest = &rest[length..];
    }
    tokens
}

/// How long the comment `code` starts with is, when it starts with one. A shell's `#` begins a
/// comment only after a space, as in `$#` it doesn't.
fn comment_length(code: &str, language: CodeLanguage, after_word: bool) -> Option<usize> {
    if language.block_comments() && code.starts_with("/*") {
        return Some(code[2..].find("*/").map_or(code.len(), |end| end + 4));
    }
    let line = language
        .line_comments()
        .iter()
        .find(|start| code.starts_with(**start))?;
    if language == CodeLanguage::Shell && *line == "#" && after_word {
        return None;
    }
    Some(code.find('\n').unwrap_or(code.len()))
}

/// How long the string `code` starts with is, its quotes included. A backslash keeps the next
/// character in, except in SQL, where a quote is doubled, and in Go's raw strings.
fn string_length(code: &str, quote: char, language: CodeLanguage) -> usize {
    let escapes = language != CodeLanguage::Sql && quote != '`';
    let mut characters = code.char_indices().skip(1);
    while let Some((at, character)) = characters.next() {
        if escapes && character == '\\' {
            characters.next();
        } else if character == quote {
            if language == CodeLanguage::Sql && code[at + 1..].starts_with(quote) {
                characters.next();
                continue;
            }
            return at + quote.len_utf8();
        } else if character == '\n' && quote != '`' && language != CodeLanguage::Sql {
            return at;
        }
    }
    code.len()
}

/// A value as JSON, a tree whose objects and lists fold, with no script:
///
/// ```ignore
/// JsonView::new(&payload).folded_from(2)
/// ```
#[derive(Clone, Debug)]
#[must_use]
pub struct JsonView(pub(super) Block);

impl JsonView {
    /// Anything serde writes; a value it can't write shows as `null`.
    pub fn new(value: &impl Serialize) -> Self {
        let value = serde_json::to_value(value).unwrap_or_default();
        let mut block = Block::new("json");
        block.set("tree", node(None, &value, 0));
        block.set("folded_from", u32::MAX);
        Self(block)
    }

    /// The objects and lists from `depth` on start folded: `0` folds the whole value, `1` shows
    /// its top level and folds what is inside. Everything is open by default.
    pub fn folded_from(mut self, depth: u8) -> Self {
        self.0.set("folded_from", depth);
        self
    }
}

/// A value of the tree as the template draws it: its key, what kind it is, and its text or the
/// values inside it.
fn node(key: Option<&str>, value: &Value, depth: u32) -> Value {
    let (kind, children): (&str, Vec<Value>) = match value {
        Value::Object(fields) => (
            "object",
            fields
                .iter()
                .map(|(key, value)| node(Some(key), value, depth + 1))
                .collect(),
        ),
        Value::Array(items) => ("array", items.iter().map(|item| node(None, item, depth + 1)).collect()),
        Value::String(_) => ("string", Vec::new()),
        Value::Number(_) => ("number", Vec::new()),
        Value::Bool(_) => ("boolean", Vec::new()),
        Value::Null => ("null", Vec::new()),
    };
    let text = (children.is_empty() && !matches!(kind, "object" | "array")).then(|| value.to_string());
    serde_json::json!({
        "key": key,
        "kind": kind,
        "text": text,
        "depth": depth,
        "children": children,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(code: &str, language: CodeLanguage) -> Vec<(&'static str, String)> {
        tokens(code, language)
            .into_iter()
            .filter(|token| !token.kind.is_empty())
            .map(|token| (token.kind, token.text))
            .collect()
    }

    fn whole(code: &str, language: CodeLanguage) -> String {
        tokens(code, language).into_iter().map(|token| token.text).collect()
    }

    #[test]
    fn sql_words_strings_numbers_and_comments() {
        let code = "SELECT name FROM orders -- the paid\nWHERE note = 'it''s' AND total > 10.5";
        assert_eq!(
            kinds(code, CodeLanguage::Sql),
            [
                ("keyword", "SELECT".to_owned()),
                ("keyword", "FROM".to_owned()),
                ("comment", "-- the paid".to_owned()),
                ("keyword", "WHERE".to_owned()),
                ("string", "'it''s'".to_owned()),
                ("keyword", "AND".to_owned()),
                ("number", "10.5".to_owned()),
            ]
        );
        assert_eq!(whole(code, CodeLanguage::Sql), code);
    }

    #[test]
    fn json_keys_differ_from_strings() {
        let code = r#"{"name": "Olena \"O\"", "paid": true, "lines": [1, null]}"#;
        assert_eq!(
            kinds(code, CodeLanguage::Json),
            [
                ("key", r#""name""#.to_owned()),
                ("string", r#""Olena \"O\"""#.to_owned()),
                ("key", r#""paid""#.to_owned()),
                ("keyword", "true".to_owned()),
                ("key", r#""lines""#.to_owned()),
                ("number", "1".to_owned()),
                ("keyword", "null".to_owned()),
            ]
        );
    }

    #[test]
    fn a_shell_comment_needs_a_space_before_it() {
        assert_eq!(
            kinds("echo $# # count", CodeLanguage::Shell),
            [("keyword", "echo".to_owned()), ("comment", "# count".to_owned())]
        );
    }

    #[test]
    fn code_that_never_closes_stays_whole() {
        for (code, language) in [
            ("let s = \"open", CodeLanguage::Rust),
            ("/* open", CodeLanguage::Go),
            ("$x = 'a\\'b", CodeLanguage::Php),
            ("é ü ✓ 1", CodeLanguage::Rust),
        ] {
            assert_eq!(whole(code, language), code);
        }
        assert_eq!(kinds("plain words", CodeLanguage::Text), []);
    }

    #[test]
    fn a_tree_knows_its_depths() {
        let tree = node(None, &serde_json::json!({ "lines": [{ "qty": 2 }] }), 0);
        assert_eq!(tree["kind"], "object");
        let lines = &tree["children"][0];
        assert_eq!((&lines["key"], &lines["depth"]), (&"lines".into(), &1.into()));
        let quantity = &lines["children"][0]["children"][0];
        assert_eq!((&quantity["text"], &quantity["depth"]), (&"2".into(), &3.into()));
    }
}
