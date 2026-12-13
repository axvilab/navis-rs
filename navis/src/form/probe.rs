//! What a form's input struct is made of, asked from its `Deserialize`.
//!
//! An input struct is the application's own description of what a form may write. Its derived
//! `Deserialize` already knows every field's name and what kind of value it takes, so a form can
//! be built from the struct alone, with no database and no row to look at: deserializing from a
//! probe makes the struct say its fields, then each field say its kind, and stops there.
//!
//! Each pass goes down one path, such as `parts`, then an item of the list, then `quantity`, and
//! hears what is at its end: a value of some kind, a struct and its field names, a list or a map.
//! A list's item, a map's value and a struct's fields are each asked in a pass of their own.

use std::fmt;

use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, SeqAccess, Visitor};

/// What shape of value a field takes, as the input struct declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueShape {
    /// Text, and what else is written as text, such as decimals.
    Text,
    /// A password (the framework's `Password`): never shown, never filled in from the record.
    Password,
    /// A calendar date.
    Date,
    /// A time of day.
    Time,
    /// A date and a time of day, without a zone.
    DateTime,
    /// A point in time.
    Moment,
    /// An uploaded file.
    File,
    Integer,
    /// A number with a fraction.
    Number,
    Boolean,
    /// One of these values.
    Choice(Vec<&'static str>),
    /// Several values of one kind, such as a `Vec<String>`.
    List(Box<ValueShape>),
    /// Values under keys the user names, such as a `BTreeMap<String, String>`.
    Map(Box<ValueShape>),
    /// A struct with fields of its own.
    Group(Vec<Field>),
    /// Something a form can't ask for.
    Other,
}

/// A field of an input struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub kind: ValueShape,
    /// The field is an `Option`, so it may be left empty.
    pub optional: bool,
    /// The field is the framework's `Sometimes`, which a request may leave out.
    pub sometimes: bool,
}

/// How the table's search finds a term in a column of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Search {
    /// Text holding the term.
    Contains,
    /// A whole number equal to the term, such as an id.
    Equals,
    /// An enum's values whose words, as the panel shows them, hold the term.
    Words,
}

impl ValueShape {
    /// How the table's search looks in a column of this kind: text, a whole number and an enum's
    /// values; `None` for any other kind, which a filter narrows instead.
    pub(crate) const fn search(&self) -> Option<Search> {
        match self {
            Self::Text => Some(Search::Contains),
            Self::Integer => Some(Search::Equals),
            Self::Choice(_) => Some(Search::Words),
            _ => None,
        }
    }
}

impl Field {
    /// Whether a form may leave the field out: it is an `Option` or a `Sometimes`.
    #[must_use]
    pub const fn may_be_left_out(&self) -> bool {
        self.optional || self.sometimes
    }
}

/// The fields of the input struct `T`, in the order it declares them. Empty when `T` isn't a
/// struct with named fields.
#[must_use]
pub fn fields<T: DeserializeOwned>() -> Vec<Field> {
    match describe::<T>(&mut Vec::new()).kind {
        ValueShape::Group(fields) => fields,
        _ => Vec::new(),
    }
}

/// What kind of value `T` is, and whether it is an `Option`: a model column's type, for one.
pub(crate) fn kind_of<T: DeserializeOwned>() -> (ValueShape, bool) {
    let found = describe::<T>(&mut Vec::new());
    (found.kind, found.optional)
}

/// How deep lists, maps and structs inside each other are followed, which also stops a type
/// that holds itself.
const DEEPEST: usize = 6;

/// One step down from a value: to a struct's field, a list's item or a map's value.
#[derive(Clone, Copy)]
enum Step {
    Field(&'static str),
    Item,
    Value,
}

/// What a pass found at the end of its path.
struct Found {
    kind: ValueShape,
    optional: bool,
    sometimes: bool,
}

/// What the value at the end of `path` is, and whether it is optional.
fn describe<T: DeserializeOwned>(path: &mut Vec<Step>) -> Found {
    let mut heard = Heard {
        shape: Shape::Unknown,
        optional: false,
        sometimes: false,
    };
    let _ = T::deserialize(Down {
        path,
        heard: &mut heard,
    });
    let deeper = |path: &mut Vec<Step>, step| -> Found {
        if path.len() >= DEEPEST {
            return Found {
                kind: ValueShape::Other,
                optional: false,
                sometimes: false,
            };
        }
        path.push(step);
        let found = describe::<T>(path);
        path.pop();
        found
    };
    let kind = match heard.shape {
        Shape::Leaf(kind) => kind,
        Shape::Seq => ValueShape::List(Box::new(deeper(path, Step::Item).kind)),
        Shape::Map => ValueShape::Map(Box::new(deeper(path, Step::Value).kind)),
        Shape::Struct(names) => ValueShape::Group(
            names
                .iter()
                .map(|name| {
                    let found = deeper(path, Step::Field(name));
                    Field {
                        name,
                        kind: found.kind,
                        optional: found.optional,
                        sometimes: found.sometimes,
                    }
                })
                .collect(),
        ),
        Shape::Unknown => ValueShape::Other,
    };
    Found {
        kind,
        optional: heard.optional,
        sometimes: heard.sometimes,
    }
}

/// What a pass heard at the end of its path.
struct Heard {
    shape: Shape,
    optional: bool,
    sometimes: bool,
}

enum Shape {
    Leaf(ValueShape),
    Struct(&'static [&'static str]),
    Seq,
    Map,
    Unknown,
}

/// The error every probe ends with: it only listens, it never produces a value.
#[derive(Debug)]
struct Stop;

impl fmt::Display for Stop {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("probe")
    }
}

impl std::error::Error for Stop {}

impl de::Error for Stop {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self
    }
}

/// Goes down `path` and hears what is at its end.
struct Down<'a> {
    path: &'a [Step],
    heard: &'a mut Heard,
}

impl Down<'_> {
    /// At the end of the path, this is what is there; before it, the path went wrong.
    fn heard<T>(self, shape: impl FnOnce() -> Shape) -> Result<T, Stop> {
        if self.path.is_empty() {
            self.heard.shape = shape();
        }
        Err(Stop)
    }

    fn leaf<T>(self, kind: ValueShape) -> Result<T, Stop> {
        self.heard(|| Shape::Leaf(kind))
    }
}

macro_rules! hears {
    ($($method:ident => $kind:expr,)*) => {
        $(
            fn $method<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Stop> {
                self.leaf($kind)
            }
        )*
    };
}

impl<'de> Deserializer<'de> for Down<'_> {
    type Error = Stop;

    hears! {
        deserialize_bool => ValueShape::Boolean,
        deserialize_i8 => ValueShape::Integer,
        deserialize_i16 => ValueShape::Integer,
        deserialize_i32 => ValueShape::Integer,
        deserialize_i64 => ValueShape::Integer,
        deserialize_i128 => ValueShape::Integer,
        deserialize_u8 => ValueShape::Integer,
        deserialize_u16 => ValueShape::Integer,
        deserialize_u32 => ValueShape::Integer,
        deserialize_u64 => ValueShape::Integer,
        deserialize_u128 => ValueShape::Integer,
        deserialize_f32 => ValueShape::Number,
        deserialize_f64 => ValueShape::Number,
        deserialize_char => ValueShape::Text,
        deserialize_bytes => ValueShape::Other,
        deserialize_byte_buf => ValueShape::Other,
        deserialize_unit => ValueShape::Other,
        deserialize_identifier => ValueShape::Text,
        deserialize_ignored_any => ValueShape::Other,
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        let kind = written_as_text(&visitor);
        self.leaf(kind)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        let kind = written_as_text(&visitor);
        self.leaf(kind)
    }

    // A type that takes whatever comes is shown as text.
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        let kind = written_as_text(&visitor);
        self.leaf(kind)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        if self.path.is_empty() {
            self.heard.optional = true;
        }
        // What matters is what the `Option` holds.
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, name: &'static str, visitor: V) -> Result<V::Value, Stop> {
        // The framework's `Sometimes`, which a request may leave out, says its name.
        if name == "Sometimes" && self.path.is_empty() {
            self.heard.sometimes = true;
        }
        // The framework's uploaded file is read as a newtype that says what it is.
        if expecting(&visitor) == "an uploaded file" {
            return self.leaf(ValueShape::File);
        }
        // So is its password, which says what it is the same way.
        if expecting(&visitor) == "a password string" {
            return self.leaf(ValueShape::Password);
        }
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, Stop> {
        self.leaf(ValueShape::Choice(variants.to_vec()))
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(self, _name: &'static str, _visitor: V) -> Result<V::Value, Stop> {
        self.leaf(ValueShape::Other)
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, _len: usize, _visitor: V) -> Result<V::Value, Stop> {
        self.leaf(ValueShape::Other)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _len: usize,
        _visitor: V,
    ) -> Result<V::Value, Stop> {
        self.leaf(ValueShape::Other)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        match self.path.split_first() {
            None => self.heard(|| Shape::Seq),
            Some((Step::Item, rest)) => visitor.visit_seq(OneItem(Some(Down {
                path: rest,
                heard: self.heard,
            }))),
            Some(_) => Err(Stop),
        }
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        match self.path.split_first() {
            None => self.heard(|| Shape::Map),
            Some((Step::Value, rest)) => visitor.visit_map(OneEntry {
                key: "key",
                value: Some(Down {
                    path: rest,
                    heard: self.heard,
                }),
            }),
            Some(_) => Err(Stop),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Stop> {
        match self.path.split_first() {
            None => self.heard(|| Shape::Struct(fields)),
            Some((Step::Field(name), rest)) => visitor.visit_map(OneEntry {
                key: name,
                value: Some(Down {
                    path: rest,
                    heard: self.heard,
                }),
            }),
            Some(_) => Err(Stop),
        }
    }
}

/// A map or struct with one entry, whose value is asked of the probe.
struct OneEntry<'a> {
    key: &'static str,
    value: Option<Down<'a>>,
}

impl<'de> MapAccess<'de> for OneEntry<'_> {
    type Error = Stop;

    fn next_key_seed<K: de::DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Stop> {
        if self.value.is_none() {
            return Ok(None);
        }
        seed.deserialize(de::value::BorrowedStrDeserializer::new(self.key))
            .map(Some)
    }

    fn next_value_seed<V: de::DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Stop> {
        let down = self.value.take().ok_or(Stop)?;
        seed.deserialize(down)
    }
}

/// A list with one item, which is asked of the probe.
struct OneItem<'a>(Option<Down<'a>>);

impl<'de> SeqAccess<'de> for OneItem<'_> {
    type Error = Stop;

    fn next_element_seed<T: de::DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Stop> {
        match self.0.take() {
            Some(down) => seed.deserialize(down).map(Some),
            None => Ok(None),
        }
    }
}

/// What a type says it expects, such as "a date string".
fn expecting<'de, V: Visitor<'de>>(visitor: &V) -> String {
    struct Expecting<'a, V>(&'a V);

    impl<'de, V: Visitor<'de>> fmt::Display for Expecting<'_, V> {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            self.0.expecting(formatter)
        }
    }

    Expecting(visitor).to_string()
}

/// What a value written as text is, by what its type says it expects. The framework's date and
/// time types (from `jiff`) say "a date string", "a timestamp string" and so on.
fn written_as_text<'de, V: Visitor<'de>>(visitor: &V) -> ValueShape {
    match expecting(visitor).as_str() {
        "a date string" => ValueShape::Date,
        "a time string" => ValueShape::Time,
        "a datetime string" => ValueShape::DateTime,
        "a timestamp string" => ValueShape::Moment,
        _ => ValueShape::Text,
    }
}

#[cfg(test)]
mod tests {
    use super::{Field, ValueShape, fields};
    use laravel::Enum;
    use laravel::hash::Password;
    use laravel::time::Timestamp;
    use laravel::time::civil::Date;
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    #[serde(rename_all = "snake_case")]
    enum Status {
        Active,
        OnHold,
    }

    #[laravel::input]
    #[validate(anyone)]
    struct StoreProduct {
        #[validate(required, max_length(120))]
        name: String,
        price_cents: i64,
        weight: Option<f64>,
        is_featured: bool,
        status: Status,
        released_on: Option<Date>,
        published_at: Option<Timestamp>,
        opens_at: laravel::time::civil::Time,
        starts: laravel::time::civil::DateTime,
        password: Password,
        photo: Option<laravel::http::UploadedFile>,
        #[serde(default)]
        tag_ids: Vec<i64>,
        tags: Vec<String>,
        statuses: Option<Vec<Status>>,
        parts: Vec<Part>,
        specs: std::collections::BTreeMap<String, String>,
        shipping: Address,
        photos: Vec<laravel::http::UploadedFile>,
    }

    #[laravel::input]
    struct Part {
        name: String,
        quantity: Option<u32>,
    }

    #[laravel::input]
    struct Address {
        city: String,
        lines: Vec<String>,
    }

    #[test]
    fn an_input_struct_says_its_fields_and_their_kinds() {
        let field = |name, kind, optional| Field {
            name,
            kind,
            optional,
            sometimes: false,
        };
        assert_eq!(
            fields::<StoreProduct>(),
            vec![
                field("name", ValueShape::Text, false),
                field("price_cents", ValueShape::Integer, false),
                field("weight", ValueShape::Number, true),
                field("is_featured", ValueShape::Boolean, false),
                field("status", ValueShape::Choice(vec!["active", "on_hold"]), false),
                field("released_on", ValueShape::Date, true),
                field("published_at", ValueShape::Moment, true),
                field("opens_at", ValueShape::Time, false),
                field("starts", ValueShape::DateTime, false),
                field("password", ValueShape::Password, false),
                field("photo", ValueShape::File, true),
                field("tag_ids", ValueShape::List(Box::new(ValueShape::Integer)), false),
                field("tags", ValueShape::List(Box::new(ValueShape::Text)), false),
                field(
                    "statuses",
                    ValueShape::List(Box::new(ValueShape::Choice(vec!["active", "on_hold"]))),
                    true
                ),
                field(
                    "parts",
                    ValueShape::List(Box::new(ValueShape::Group(vec![
                        field("name", ValueShape::Text, false),
                        field("quantity", ValueShape::Integer, true),
                    ]))),
                    false
                ),
                field("specs", ValueShape::Map(Box::new(ValueShape::Text)), false),
                field(
                    "shipping",
                    ValueShape::Group(vec![
                        field("city", ValueShape::Text, false),
                        field("lines", ValueShape::List(Box::new(ValueShape::Text)), false),
                    ]),
                    false
                ),
                field("photos", ValueShape::List(Box::new(ValueShape::File)), false),
            ]
        );
    }

    #[laravel::input]
    struct UpdateProduct {
        name: laravel::validation::Sometimes<String>,
        note: laravel::validation::Sometimes<Option<String>>,
        sku: String,
    }

    #[test]
    fn a_field_a_request_may_leave_out_says_so() {
        let found = fields::<UpdateProduct>();
        let left_out: Vec<(&str, bool, bool)> = found
            .iter()
            .map(|field| (field.name, field.sometimes, field.may_be_left_out()))
            .collect();
        assert_eq!(
            left_out,
            vec![("name", true, true), ("note", true, true), ("sku", false, false)]
        );
        assert_eq!(found[0].kind, ValueShape::Text);
        assert!(!found[0].optional);
        assert!(found[1].optional);
    }

    #[test]
    fn what_is_not_a_struct_has_no_fields() {
        assert!(fields::<String>().is_empty());
        assert!(fields::<Vec<i64>>().is_empty());
    }

    #[derive(serde::Deserialize)]
    struct Node {
        #[allow(dead_code)]
        children: Vec<Node>,
    }

    #[test]
    fn a_type_that_holds_itself_is_followed_only_so_deep() {
        let found = fields::<Node>();
        assert_eq!(found.len(), 1);
    }
}
