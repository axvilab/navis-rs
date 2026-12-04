//! What a form's input struct is made of, asked from its `Deserialize`.
//!
//! An input struct is the application's own description of what a form may write. Its derived
//! `Deserialize` already knows every field's name and what kind of value it takes, so a form can
//! be built from the struct alone, with no database and no row to look at: deserializing from a
//! [`Probe`] makes the struct say its fields, then each field say its kind, and stops there.

use std::fmt;

use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, Visitor};

/// What kind of value a field takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// Text, and what else is written as text, such as passwords and decimals.
    Text,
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
    /// Several values.
    List,
    /// A nested struct or map.
    Other,
}

/// A field of an input struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub kind: FieldKind,
    /// The field is an `Option`, so it may be left empty.
    pub optional: bool,
}

/// The fields of the input struct `T`, in the order it declares them. Empty when `T` isn't a
/// struct with named fields.
#[must_use]
pub fn fields<T: DeserializeOwned>() -> Vec<Field> {
    let mut names: &'static [&'static str] = &[];
    let _ = T::deserialize(Names(&mut names));
    names
        .iter()
        .map(|name| {
            let mut field = Field {
                name,
                kind: FieldKind::Other,
                optional: false,
            };
            let _ = T::deserialize(OneField(&mut field));
            field
        })
        .collect()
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

/// Hears the struct's field names.
struct Names<'a>(&'a mut &'static [&'static str]);

impl<'de> Deserializer<'de> for Names<'_> {
    type Error = Stop;

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, Stop> {
        *self.0 = fields;
        Err(Stop)
    }

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Stop> {
        Err(Stop)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option
        unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier ignored_any
    }
}

/// Offers the struct one field, to hear what that field asks for.
struct OneField<'a>(&'a mut Field);

impl<'de> Deserializer<'de> for OneField<'_> {
    type Error = Stop;

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Stop> {
        visitor.visit_map(OneEntry {
            field: self.0,
            given: false,
        })
    }

    fn deserialize_any<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Stop> {
        Err(Stop)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option
        unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier ignored_any
    }
}

struct OneEntry<'a> {
    field: &'a mut Field,
    given: bool,
}

impl<'de> MapAccess<'de> for OneEntry<'_> {
    type Error = Stop;

    fn next_key_seed<K: de::DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Stop> {
        if self.given {
            return Ok(None);
        }
        self.given = true;
        seed.deserialize(de::value::BorrowedStrDeserializer::new(self.field.name))
            .map(Some)
    }

    fn next_value_seed<V: de::DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Stop> {
        seed.deserialize(Kind(self.field))
    }
}

/// Hears which kind of value a field asks for.
struct Kind<'a>(&'a mut Field);

impl Kind<'_> {
    fn heard<T>(self, kind: FieldKind) -> Result<T, Stop> {
        self.0.kind = kind;
        Err(Stop)
    }
}

macro_rules! hears {
    ($($method:ident => $kind:expr,)*) => {
        $(
            fn $method<V: Visitor<'de>>(self, _visitor: V) -> Result<V::Value, Stop> {
                self.heard($kind)
            }
        )*
    };
}

impl<'de> Deserializer<'de> for Kind<'_> {
    type Error = Stop;

    hears! {
        deserialize_bool => FieldKind::Boolean,
        deserialize_i8 => FieldKind::Integer,
        deserialize_i16 => FieldKind::Integer,
        deserialize_i32 => FieldKind::Integer,
        deserialize_i64 => FieldKind::Integer,
        deserialize_i128 => FieldKind::Integer,
        deserialize_u8 => FieldKind::Integer,
        deserialize_u16 => FieldKind::Integer,
        deserialize_u32 => FieldKind::Integer,
        deserialize_u64 => FieldKind::Integer,
        deserialize_u128 => FieldKind::Integer,
        deserialize_f32 => FieldKind::Number,
        deserialize_f64 => FieldKind::Number,
        deserialize_char => FieldKind::Text,
        deserialize_bytes => FieldKind::Other,
        deserialize_byte_buf => FieldKind::Other,
        deserialize_unit => FieldKind::Other,
        deserialize_seq => FieldKind::List,
        deserialize_map => FieldKind::Other,
        deserialize_identifier => FieldKind::Text,
        deserialize_ignored_any => FieldKind::Other,
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        let kind = written_as_text(&visitor);
        self.heard(kind)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        let kind = written_as_text(&visitor);
        self.heard(kind)
    }

    // A type that takes whatever comes is shown as text.
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        let kind = written_as_text(&visitor);
        self.heard(kind)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Stop> {
        self.0.optional = true;
        // The kind is what the `Option` holds.
        visitor.visit_some(self)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(self, _name: &'static str, visitor: V) -> Result<V::Value, Stop> {
        // The framework's uploaded file is read as a newtype that says what it is.
        if expecting(&visitor) == "an uploaded file" {
            return self.heard(FieldKind::File);
        }
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        variants: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, Stop> {
        self.heard(FieldKind::Choice(variants.to_vec()))
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(self, _name: &'static str, _visitor: V) -> Result<V::Value, Stop> {
        self.heard(FieldKind::Other)
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, _len: usize, _visitor: V) -> Result<V::Value, Stop> {
        self.heard(FieldKind::List)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _len: usize,
        _visitor: V,
    ) -> Result<V::Value, Stop> {
        self.heard(FieldKind::List)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> Result<V::Value, Stop> {
        self.heard(FieldKind::Other)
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
fn written_as_text<'de, V: Visitor<'de>>(visitor: &V) -> FieldKind {
    match expecting(visitor).as_str() {
        "a date string" => FieldKind::Date,
        "a time string" => FieldKind::Time,
        "a datetime string" => FieldKind::DateTime,
        "a timestamp string" => FieldKind::Moment,
        _ => FieldKind::Text,
    }
}

#[cfg(test)]
mod tests {
    use super::{Field, FieldKind, fields};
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
    }

    #[test]
    fn an_input_struct_says_its_fields_and_their_kinds() {
        let field = |name, kind, optional| Field { name, kind, optional };
        assert_eq!(
            fields::<StoreProduct>(),
            vec![
                field("name", FieldKind::Text, false),
                field("price_cents", FieldKind::Integer, false),
                field("weight", FieldKind::Number, true),
                field("is_featured", FieldKind::Boolean, false),
                field("status", FieldKind::Choice(vec!["active", "on_hold"]), false),
                field("released_on", FieldKind::Date, true),
                field("published_at", FieldKind::Moment, true),
                field("opens_at", FieldKind::Time, false),
                field("starts", FieldKind::DateTime, false),
                field("password", FieldKind::Text, false),
                field("photo", FieldKind::File, true),
                field("tag_ids", FieldKind::List, false),
            ]
        );
    }

    #[test]
    fn what_is_not_a_struct_has_no_fields() {
        assert!(fields::<String>().is_empty());
        assert!(fields::<Vec<i64>>().is_empty());
    }
}
