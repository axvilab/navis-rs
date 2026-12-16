//! Fields whose options depend on what another field holds: `.options_for(..)` for a picker's
//! records, `.choices_for(..)` for an enum's values.

use serde::de::DeserializeOwned;

use super::*;
use crate::i18n::Reader;
use crate::kind::{Fills, Reading};
use crate::relation::from_text;
use crate::value::{Choosable, Holds};

/// What a field offers for the value of the other field it waits for.
#[derive(Clone)]
pub(crate) enum Offers {
    /// The related records, by the field's own `.options(..)` and the other's value.
    Records(Arc<ByValue>),
    /// The records of the kind the other field holds: the two fields of a morph-to, which say
    /// whether a kind is one it leads to.
    Kinds(fn(&str) -> bool),
    /// The values of an enum, as the form sends them; `None` when the other's value isn't one of
    /// its type.
    Values(Arc<ChoicesByValue>),
}

/// Narrows a picker's records by what `.options(..)` says and the other field's value.
type ByValue = dyn Fn(Option<Narrowing>, Option<String>) -> Narrowing + Send + Sync;

/// The values offered for the other field's value.
type ChoicesByValue = dyn Fn(&str) -> Option<Vec<String>> + Send + Sync;

impl Offers {
    fn records<N: Model, V: DeserializeOwned + 'static>(
        narrow: impl Fn(Builder<N>, V) -> Builder<N> + Send + Sync + 'static,
    ) -> Self {
        let narrow = Arc::new(narrow);
        Self::Records(Arc::new(move |options, value| {
            let narrow = Arc::clone(&narrow);
            Narrowing::new::<N>(Arc::new(move |query| {
                let query = match options.as_ref().and_then(Narrowing::of::<N>) {
                    Some(options) => options(query),
                    None => query,
                };
                match value.as_deref().and_then(value_of::<V>) {
                    Some(value) => narrow(query, value),
                    // `db::any` of nothing matches no row.
                    None => query.filter(laravel::db::any(Vec::<laravel::db::Condition>::new())),
                }
            }))
        }))
    }

    fn values<V: DeserializeOwned, L: IntoIterator<Item: Serialize>>(
        choices: impl Fn(V) -> L + Send + Sync + 'static,
    ) -> Self {
        Self::Values(Arc::new(move |value| {
            let offered = choices(value_of::<V>(value)?);
            Some(offered.into_iter().filter_map(|choice| as_sent(&choice)).collect())
        }))
    }
}

/// The value of type `V` that `text`, what a form sends, stands for; a box sends `1` or `0`.
fn value_of<V: DeserializeOwned>(text: &str) -> Option<V> {
    from_text(text).or_else(|| match text {
        "1" => from_text("true"),
        "0" => from_text("false"),
        _ => None,
    })
}

/// A value as a form sends it.
fn as_sent(value: &impl Serialize) -> Option<String> {
    match serde_json::to_value(value).ok()? {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text),
        other => Some(other.to_string()),
    }
}

/// The other field a field waits for, and what it offers for its value.
#[derive(Clone)]
pub(crate) struct Depends {
    pub other: &'static str,
    pub offers: Offers,
}

/// A field that waits for another, in the form for a record or for a new record.
#[derive(Clone)]
pub(crate) struct Wait {
    pub field: &'static str,
    /// The form sends the field; one it shows disabled only shows what it holds.
    pub sent: bool,
    /// Left out of a request, the field keeps what its record has.
    pub kept: bool,
    pub other: &'static str,
    /// Where the other field's value is read.
    pub from: From,
    /// How the other field's text is read.
    kind: Option<Fills>,
    offers: Offers,
}

impl Wait {
    /// What the other field holds as its input struct reads it, from its text, `typed`; none
    /// when its kind can't read it.
    pub(crate) fn read(&self, typed: &str, reader: Reader<'_>) -> Option<String> {
        let Some(kind) = &self.kind else {
            return Some(typed.to_owned());
        };
        let formats = Formats::new(reader.lang);
        let cx = FieldContext {
            name: self.other,
            lang: reader.lang,
            i18n: reader.i18n,
            formats: &formats,
            zone: reader.zone,
            now: laravel::time::Timestamp::now(),
        };
        match kind.read(typed, &cx).0 {
            Reading::Value(value) => Some(value),
            Reading::LeftOut | Reading::Invalid(_) => None,
        }
    }

    /// Whether the other field holds what a morph-to's record is, and `kind` is one of those.
    pub(crate) fn is_kind(&self, kind: &str) -> Option<bool> {
        match &self.offers {
            Offers::Kinds(parses) => Some(parses(kind)),
            Offers::Records(_) | Offers::Values(_) => None,
        }
    }

    /// The values the field offers for `value`, what the other field holds: none of them without
    /// one. `None` for a field that picks records.
    pub(crate) fn values(&self, value: Option<&str>) -> Option<Vec<String>> {
        match &self.offers {
            Offers::Records(_) | Offers::Kinds(_) => None,
            Offers::Values(choices) => Some(value.and_then(|value| choices(value)).unwrap_or_default()),
        }
    }
}

/// What the form's template draws of a field that waits for another.
#[derive(Debug, Serialize)]
pub(crate) struct WaitView {
    /// The other field, when the form sends it: the script follows it.
    pub other: Option<&'static str>,
    /// What the other field held when this one was drawn, as the form sends it.
    pub given: String,
    /// What the field says while the other is empty.
    pub first: Option<String>,
    /// Says that the value sent doesn't fit the other's and was cleared.
    pub cleared: Option<String>,
}

impl<M: Model> FormSpec<M> {
    /// Stops at start when the input struct has no field `other`, or it holds no single value.
    #[track_caller]
    fn depends_on(&mut self, other: &'static str, offers: Offers) {
        let model = M::META.name;
        let field = self.last().field.name;
        let Some(named) = self.fields.iter().find(|spec| spec.field.name == other) else {
            panic!(
                "Navis: the form of `{model}` offers the options of `{field}` for what `{other}` holds, but its input struct has no `{other}`"
            );
        };
        assert!(
            !matches!(
                named.field.kind,
                ValueShape::File
                    | ValueShape::Password
                    | ValueShape::List(_)
                    | ValueShape::Map(_)
                    | ValueShape::Group(_)
                    | ValueShape::Other
            ),
            "Navis: the form of `{model}` offers the options of `{field}` for what `{other}` holds, which isn't one value"
        );
        self.last().depends = Some(Depends { other, offers });
    }

    /// Stops at start when the field `other`, named by its relation, holds another column of the
    /// related record than its key.
    #[track_caller]
    fn check_holds_key(&mut self, other: &'static str) {
        let by_column = self.relations.iter().flatten().any(|relation| {
            matches!(relation.kind, RelationKind::BelongsTo { foreign_key, owner: Some(_) } if foreign_key == other)
        });
        let field = self.last().field.name;
        assert!(
            !by_column,
            "Navis: the form of `{}` offers the options of `{field}` for the key of the record `{other}` picks, but `{other}` holds another column (`owner = ..`); name the field by its column",
            M::META.name
        );
    }

    /// Stops at start when a field waits for itself or for one after it, so the fields can be
    /// drawn and checked in the form's order; or when `choices_for` follows a field without
    /// fixed choices.
    pub(super) fn check_depends(&self) {
        let model = M::META.name;
        let order: Vec<&'static str> = in_named_order(&self.fields)
            .iter()
            .map(|spec| spec.field.name)
            .collect();
        for (at, name) in order.iter().enumerate() {
            let Some(spec) = self.fields.iter().find(|spec| spec.field.name == *name) else {
                continue;
            };
            let Some(depends) = &spec.depends else { continue };
            let other = depends.other;
            // A morph-to's two fields are drawn as one.
            if spec.kind_field.is_some() {
                assert!(
                    self.only_in(name, true) == self.only_in(other, true)
                        && self.only_in(name, false) == self.only_in(other, false),
                    "Navis: the form of `{model}` has `{other}` and `{name}` in different input structs, and both name one record; add the one each lacks"
                );
                continue;
            }
            assert!(
                other != *name,
                "Navis: the form of `{model}` offers the options of `{name}` for what `{name}` itself holds"
            );
            assert!(
                order[..at].contains(&other),
                "Navis: the form of `{model}` offers the options of `{name}` for what `{other}` holds, which comes after it; name `{other}` first"
            );
            if matches!(depends.offers, Offers::Values(_)) {
                assert!(
                    spec.fills().is_some_and(|kind| kind.name() == "select"),
                    "Navis: the form of `{model}` gives `{name}` its choices with `.choices_for(..)`, but it has no fixed choices: it takes an enum's value, or a field kind that draws `Control::select(..)`"
                );
            }
        }
    }

    /// The fields that wait for another in the form for a record, when `editing`, or for a new
    /// record, shown to a user the fields `withheld` are kept from, in the form's order: one that
    /// waits for a field that waits itself comes after it.
    pub(crate) fn waits(&self, editing: bool, withheld: &WithheldFields) -> Vec<Wait> {
        let (hidden, disabled) = (self.hidden_in(editing, withheld), self.disabled_in(editing));
        in_named_order(&self.fields)
            .into_iter()
            .filter(|spec| !hidden.contains(&spec.field.name))
            .filter_map(|spec| {
                let Depends { other, offers } = spec.depends.clone()?;
                let from = if hidden.contains(&other) {
                    From::Absent
                } else if disabled.contains(&other) {
                    From::Shown
                } else {
                    From::Sent
                };
                Some(Wait {
                    field: spec.field.name,
                    sent: !disabled.contains(&spec.field.name),
                    kept: spec.field.sometimes,
                    other,
                    from,
                    kind: self
                        .fields
                        .iter()
                        .find(|spec| spec.field.name == other)
                        .and_then(FieldSpec::fills),
                    offers,
                })
            })
            .collect()
    }
}

impl Depends {
    /// The records the field offers for `value`, among those `options` leaves; none of them
    /// without a value.
    pub(super) fn narrowing(&self, options: Option<Narrowing>, value: Option<&str>) -> Option<Narrowing> {
        match &self.offers {
            Offers::Records(narrow) => Some(narrow(options, value.map(str::to_owned))),
            Offers::Values(_) | Offers::Kinds(_) => options,
        }
    }
}

impl<M: Model, C, I> Form<M, C, I> {
    /// Which of the related records the field offers for what another field holds: the
    /// addresses of the customer chosen, the cities of the country. The closure takes the
    /// query and the other field's value, the record's key when the other field is a
    /// belongs-to:
    ///
    /// ```ignore
    /// form.field(Order::customer)
    ///     .field(Order::address)
    ///     .options_for(Order::customer, |addresses, customer: i64| {
    ///         addresses.filter(Address::customer_id.eq(customer))
    ///     })
    /// ```
    ///
    /// While the other field is empty nothing is offered, and the field says to choose the other
    /// first. When it changes, the field offers the new value's records, and a record picked that
    /// isn't among them is cleared; without the script a button beside the field does that. The
    /// save checks the record picked against the other field's value as it was sent. It narrows
    /// what [`options`](Self::options) leaves, and the other field may wait for one before it.
    ///
    /// # Panics
    ///
    /// At start, when the input struct has no field for the other one, the other comes after
    /// this field or is this field, or is a belongs-to that holds another column than the key.
    #[must_use]
    #[track_caller]
    pub fn options_for<X, K, V>(
        mut self,
        field: X,
        narrow: impl Fn(Builder<C::Related>, V) -> Builder<C::Related> + Send + Sync + 'static,
    ) -> Self
    where
        C: PickerCursor,
        C::Related: Model,
        X: FieldOf<M, I, K, Cursor: sealed::Gives<V>>,
        V: DeserializeOwned + 'static,
    {
        self.spec
            .waits_for::<X, I, K, V>(field, Offers::records::<C::Related, V>(narrow));
        self
    }

    /// Which of its enum's values the field offers for what another field holds. The closure
    /// takes the other field's value, the record's key when that is a belongs-to:
    ///
    /// ```ignore
    /// form.field(Product::category)
    ///     .field(Product::size)
    ///     .choices_for(Product::category, |category: Category| category.sizes())
    /// ```
    ///
    /// It behaves as [`options_for`](Self::options_for) does. An action's form takes it too, on
    /// fields of its own input struct.
    ///
    /// # Panics
    ///
    /// At start, as [`options_for`](Self::options_for), and when the field has no fixed choices.
    #[must_use]
    #[track_caller]
    pub fn choices_for<X, K, V, L>(mut self, field: X, choices: impl Fn(V) -> L + Send + Sync + 'static) -> Self
    where
        C: FieldCursor,
        C::Value: Choosable + Holds<L::Item>,
        X: FieldOf<M, I, K, Cursor: sealed::Gives<V>>,
        V: DeserializeOwned + 'static,
        L: IntoIterator<Item: Serialize>,
    {
        self.spec.waits_for::<X, I, K, V>(field, Offers::values(choices));
        self
    }
}

impl<M: Model> FormSpec<M> {
    #[track_caller]
    fn waits_for<X, I, K, V>(&mut self, field: X, offers: Offers)
    where
        X: FieldOf<M, I, K, Cursor: sealed::Gives<V>>,
    {
        let (other, _) = self.name_of(field);
        if <X::Cursor as sealed::Gives<V>>::KEY {
            self.check_holds_key(other);
        }
        self.depends_on(other, offers);
    }
}

/// What ties a closure's argument to the other field's type, which no application names.
mod sealed {
    use super::{FieldCursor, Holds, Model, OnBelongsToField, OnField};

    /// The field of a form whose value another field's options are given: values of `V`.
    #[diagnostic::on_unimplemented(
        message = "`{Self}` doesn't hold a value of `{V}`",
        label = "the other field holds values of another type",
        note = "the closure takes the other field's own value: `|category: Category|` for a column of `Category` or `Option<Category>`, the related record's key, `|customer: i64|`, for a belongs-to; a many-to-many holds several records, which no field waits for"
    )]
    pub trait Gives<V>: FieldCursor {
        /// The value is the key of the record the field picks.
        const KEY: bool;
    }

    #[diagnostic::do_not_recommend]
    impl<T: Holds<V>, V> Gives<V> for OnField<T> {
        const KEY: bool = false;
    }

    #[diagnostic::do_not_recommend]
    impl<N: Model<Key = V>, V> Gives<V> for OnBelongsToField<N> {
        const KEY: bool = true;
    }
}

#[cfg(test)]
mod tests {
    use laravel::Enum;
    use laravel::model::model;
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::form::probe;

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    #[serde(rename_all = "snake_case")]
    enum Rig {
        Sloop,
        Ketch,
    }

    #[model]
    struct Boat {
        id: i64,
        rig: Option<Rig>,
        spare: Option<Rig>,
        length: i64,
        is_old: bool,
        launched: Option<laravel::time::civil::Date>,
    }

    #[laravel::input(fills = Boat)]
    #[validate(anyone)]
    struct StoreBoat {
        rig: Option<Rig>,
        spare: Option<Rig>,
        length: i64,
        is_old: bool,
    }

    /// The finished form `change` makes of the generated one.
    fn checked<C>(change: impl Fn(Form<Boat>) -> Form<Boat, C>) -> FormSpec<Boat> {
        let fields = probe::fields::<StoreBoat>();
        let form = FormSpec::generated(fields, None, vec![std::any::type_name::<StoreBoat>()]);
        change(Form::at(form)).finished().checked()
    }

    /// What the field `spare` offers when the one it waits for is given `value`.
    fn offered(form: &FormSpec<Boat>, value: Option<&str>) -> Vec<String> {
        let waits = form.waits(false, &WithheldFields::default());
        waits[0].values(value).unwrap()
    }

    #[test]
    fn the_closure_gets_the_other_s_value_as_its_type() {
        let by_rig = checked(|form| form.field(Boat::spare).choices_for(Boat::rig, |rig: Rig| [rig]));
        assert_eq!(offered(&by_rig, Some("ketch")), ["ketch"]);
        assert!(offered(&by_rig, Some("raft")).is_empty());
        assert!(offered(&by_rig, None).is_empty());

        let by_flag = checked(|form| {
            form.field(Boat::is_old)
                .field(Boat::spare)
                .choices_for(Boat::is_old, |old: bool| {
                    if old {
                        vec![Rig::Ketch]
                    } else {
                        vec![Rig::Sloop, Rig::Ketch]
                    }
                })
        });
        assert_eq!(offered(&by_flag, Some("1")), ["ketch"]);
        assert_eq!(offered(&by_flag, Some("0")), ["sloop", "ketch"]);

        let by_number = checked(|form| {
            form.field(Boat::length)
                .field(Boat::spare)
                .choices_for(Boat::length, |length: i64| (length > 10).then_some(Rig::Ketch))
        });
        assert_eq!(offered(&by_number, Some("12")), ["ketch"]);
        assert!(offered(&by_number, Some("7")).is_empty());
    }

    #[test]
    fn a_cell_changes_neither_of_two_fields_that_must_fit() {
        let form = checked(|form| form.field(Boat::spare).choices_for(Boat::rig, |rig: Rig| [rig]));
        let why = |name| form.refuses_cell(name).unwrap_or_default();
        assert!(why("spare").starts_with("its options depend on `rig`"));
        assert!(why("rig").starts_with("the options of `spare` depend on it"));
        assert_eq!(form.refuses_cell("length"), None);
    }

    #[test]
    #[should_panic(expected = "the form of `Boat` offers the options of `spare` for what `spare` itself holds")]
    fn a_field_doesn_t_wait_for_itself() {
        checked(|form| form.field(Boat::spare).choices_for(Boat::spare, |rig: Rig| [rig]));
    }

    #[test]
    #[should_panic(
        expected = "the form of `Boat` offers the options of `spare` for what `rig` holds, which comes after it; name `rig` first"
    )]
    fn a_field_waits_for_one_before_it() {
        checked(|form| {
            form.field(Boat::spare)
                .choices_for(Boat::rig, |rig: Rig| [rig])
                .field(Boat::rig)
        });
    }

    #[test]
    #[should_panic(
        expected = "offers the options of `spare` for what `launched` holds, but its input struct has no `launched`"
    )]
    fn the_other_is_a_field_of_the_input() {
        checked(|form| {
            form.field(Boat::spare)
                .choices_for(Boat::launched, |_: laravel::time::civil::Date| [Rig::Sloop])
        });
    }

    #[test]
    #[should_panic(expected = "gives `length` its choices with `.choices_for(..)`, but it has no fixed choices")]
    fn choices_need_fixed_ones() {
        checked(|form| form.field(Boat::length).choices_for(Boat::rig, |_: Rig| [1_i64, 2]));
    }

    #[laravel::model::morph]
    enum Moored {
        Boat(Boat),
    }

    #[model]
    struct Rope {
        id: i64,
        moors_type: laravel::model::MorphType<Moored>,
        moors_id: i64,
        #[morph_to]
        moors: laravel::model::MorphTo<Moored>,
    }

    #[laravel::input(fills = Rope)]
    #[validate(anyone)]
    struct StoreRope {
        moors_type: crate::MorphKind<laravel::model::MorphType<Moored>>,
        moors_id: i64,
    }

    /// The finished form `change` makes of the generated one, whose input for a record lacks
    /// `create_only`.
    fn of_ropes<C>(create_only: Vec<&'static str>, change: impl Fn(Form<Rope>) -> Form<Rope, C>) -> FormSpec<Rope> {
        use crate::relation::{Probe, ToMorph as _};

        let moors = (&&Probe::<Rope, _>::new(Rope::moors)).declare("moors").spec();
        let inputs = vec![std::any::type_name::<StoreRope>()];
        let form = FormSpec::generated(probe::fields::<StoreRope>(), Some(vec![moors]), inputs);
        change(Form::at(form.apart(create_only, Vec::new())))
            .finished()
            .checked()
    }

    #[test]
    fn what_is_said_of_a_morph_to_is_said_of_both_its_fields() {
        let form = of_ropes(Vec::new(), |form| {
            form.field(Rope::moors).label("Moors what").only_on_create()
        });
        let kind = form.fields.iter().find(|spec| spec.field.name == "moors_type").unwrap();
        assert_eq!(kind.label.as_deref(), Some("Moors what"));
        assert!(form.hidden_in(true, &WithheldFields::default()).contains(&"moors_type"));
        assert!(
            !form
                .hidden_in(false, &WithheldFields::default())
                .contains(&"moors_type")
        );
    }

    #[test]
    #[should_panic(
        expected = "Navis: the form of `Rope` names the field `moors_type`, which `moors_id` is drawn with; name the morph-to they hold"
    )]
    fn the_kind_is_no_field_of_its_own() {
        let _ = of_ropes(Vec::new(), |form| form.field(Rope::moors_type));
    }

    #[test]
    #[should_panic(
        expected = "Navis: the form of `Rope` has `moors_type` and `moors_id` in different input structs, and both name one record; add the one each lacks"
    )]
    fn half_a_morph_to_is_in_no_input_struct() {
        let _ = of_ropes(vec!["moors_id"], |form| form.field(Rope::moors));
    }
}
