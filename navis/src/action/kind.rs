//! What an action is, as a type: decided by the run it is given. `.run(..)` makes a row action,
//! `.run_many(..)` a bulk action and `.run_form(..)` a field's action; an option of one kind
//! exists only on that kind, and a resource or a form takes only the kind it shows.
//!
//! ```ignore
//! Action::new("restock")              // Action<Product, NotRun>
//!     .on_record()                    // Action<Product, RowDraft>: a row action's option
//!     .run(async |cx: RecordContext<User, Product>| ..)   // Action<Product, RowReady>
//! ```
//!
//! The states are zero-sized markers kept in `PhantomData`: they cost nothing when an action is
//! built.

use laravel::model::Model;

use super::{Action, Finished, Spec};

/// Not given a run yet: [`Action::new`].
pub struct NotRun;

/// A row action's option given before its run: `.on_record()` or `.shown(..)`.
pub struct RowDraft;

/// A field's action's option given before its run: `.policy_for_new(..)`.
pub struct FieldDraft;

/// Runs on one record: `.run(..)`, or [`Action::replicate`].
pub struct RowReady;

/// Runs on the selected records: `.run_many(..)`.
pub struct BulkReady;

/// Runs from a form's field: `.run_form(..)`.
pub struct FieldReady;

/// Allowed as the resource's policy allows changing the record: no `.policy(..)` or
/// `.permission(..)` given yet.
pub struct Ungated;

/// Allowed by the `.policy(..)` or the `.permission(..)` it names, or, for
/// [`Action::replicate`], by creating and viewing.
pub struct Gated;

/// A state `.run(..)` follows.
#[diagnostic::on_unimplemented(
    message = "`.run(..)` makes a row action, but this action is `{Self}` already",
    label = "the action already runs, or is another kind's",
    note = "an action runs once; `.policy_for_new(..)` is a field's action's option, and a field's action runs with `.run_form(..)`"
)]
pub trait TakesRun {}

#[diagnostic::do_not_recommend]
impl TakesRun for NotRun {}
#[diagnostic::do_not_recommend]
impl TakesRun for RowDraft {}

/// A state `.run_many(..)` follows.
#[diagnostic::on_unimplemented(
    message = "`.run_many(..)` makes a bulk action, but this action is `{Self}` already",
    label = "the action already runs, or is another kind's",
    note = "an action runs once; a bulk action runs on the selected rows, so it takes neither `.on_record()` nor `.shown(..)`, a row action's options, nor `.policy_for_new(..)`, a field's action's"
)]
pub trait TakesRunMany {}

#[diagnostic::do_not_recommend]
impl TakesRunMany for NotRun {}

/// A state `.run_form(..)` follows.
#[diagnostic::on_unimplemented(
    message = "`.run_form(..)` makes a field's action, but this action is `{Self}` already",
    label = "the action already runs, or is another kind's",
    note = "an action runs once; a field's action runs in a form's field, so it takes neither `.on_record()` nor `.shown(..)`, a row action's options"
)]
pub trait TakesRunForm {}

#[diagnostic::do_not_recommend]
impl TakesRunForm for NotRun {}
#[diagnostic::do_not_recommend]
impl TakesRunForm for FieldDraft {}

/// A state a row action's option follows, `.on_record()` or `.shown(..)`, and the state after
/// it. The options bind the state after as a type parameter, `K: TakesRowOptions<Then = Then>`,
/// not as `K::Then` in their return type: a projection there turns a wrong state into "the
/// method exists but its trait bounds were not satisfied", which drops this message.
#[diagnostic::on_unimplemented(
    message = "`.on_record()` and `.shown(..)` are a row action's options, but this action is `{Self}`",
    label = "not a row action",
    note = "a bulk action runs on the selected rows and a field's action in a form's field: neither has a row's button or a place in the record's header"
)]
pub trait TakesRowOptions {
    /// The state after the option.
    type Then;
}

#[diagnostic::do_not_recommend]
impl TakesRowOptions for NotRun {
    type Then = RowDraft;
}
#[diagnostic::do_not_recommend]
impl TakesRowOptions for RowDraft {
    type Then = RowDraft;
}
#[diagnostic::do_not_recommend]
impl TakesRowOptions for RowReady {
    type Then = RowReady;
}

/// A state `.policy_for_new(..)` follows, and the state after it.
#[diagnostic::on_unimplemented(
    message = "`.policy_for_new(..)` is a field's action's option, but this action is `{Self}`",
    label = "not a field's action",
    note = "only a field's action, `.run_form(..)`, runs in the form for a new record; a row or a bulk action runs on records that exist, and its `.policy(..)` is asked about them"
)]
pub trait TakesPolicyForNew {
    /// The state after the option.
    type Then;
}

#[diagnostic::do_not_recommend]
impl TakesPolicyForNew for NotRun {
    type Then = FieldDraft;
}
#[diagnostic::do_not_recommend]
impl TakesPolicyForNew for FieldDraft {
    type Then = FieldDraft;
}
#[diagnostic::do_not_recommend]
impl TakesPolicyForNew for FieldReady {
    type Then = FieldReady;
}

/// An action that may still name what allows it: `.policy(..)` or `.permission(..)`.
#[diagnostic::on_unimplemented(
    message = "an action is allowed by one `.policy(..)` or one `.permission(..)`, and this one is `{Self}` already",
    label = "a second gate",
    note = "keep one of them; `.allowed(..)` narrows either for the user and the record. `Action::replicate()` is allowed by the policy's `create` and `view`, and `.allowed(..)` narrows it"
)]
pub trait TakesGate {}

#[diagnostic::do_not_recommend]
impl TakesGate for Ungated {}

/// An action on one record, which [`Actions::row`](super::Actions::row) lists: one given
/// `.run(..)`, or [`Action::replicate`]. A function that makes one may return
/// `impl RowAction<Product>`.
#[diagnostic::on_unimplemented(
    message = "`.row(..)` lists an action on one record, but this is `{Self}`",
    label = "not a row action",
    note = "a row action runs with `.run(..)`; an action given `.run_many(..)` goes in `.bulk(..)`, one given `.run_form(..)` in a form field's `.suffix_action(..)`, and one given no run does nothing yet"
)]
pub trait RowAction<M: Model> {
    #[doc(hidden)]
    fn finished(self) -> Finished<M>;
}

/// An action on the selected records, which [`Actions::bulk`](super::Actions::bulk) lists:
/// one given `.run_many(..)`. A function that makes one may return `impl BulkAction<Product>`.
#[diagnostic::on_unimplemented(
    message = "`.bulk(..)` lists an action on the selected records, but this is `{Self}`",
    label = "not a bulk action",
    note = "a bulk action runs with `.run_many(..)`; an action given `.run(..)` goes in `.row(..)`, one given `.run_form(..)` in a form field's `.suffix_action(..)`, and one given no run does nothing yet"
)]
pub trait BulkAction<M: Model> {
    #[doc(hidden)]
    fn finished(self) -> Finished<M>;
}

/// An action of a form's field, which [`Form::suffix_action`](crate::Form::suffix_action)
/// takes: one given `.run_form(..)`. A function that makes one may return
/// `impl FieldAction<Product>`.
#[diagnostic::on_unimplemented(
    message = "a field's box takes an action of a form's field, but this is `{Self}`",
    label = "not a field's action",
    note = "a field's action runs with `.run_form(..)`; an action given `.run(..)` goes in a resource's `.row(..)`, one given `.run_many(..)` in `.bulk(..)`, and one given no run does nothing yet"
)]
pub trait FieldAction<M: Model> {
    #[doc(hidden)]
    fn finished(self) -> Finished<M>;
}

#[diagnostic::do_not_recommend]
impl<M: Model, I, G> RowAction<M> for Action<M, RowReady, I, G> {
    fn finished(self) -> Finished<M> {
        Finished(asked(self.spec, "a row action", &["title", "count", "label", "plural"]))
    }
}

#[diagnostic::do_not_recommend]
impl<M: Model, I, G> BulkAction<M> for Action<M, BulkReady, I, G> {
    fn finished(self) -> Finished<M> {
        Finished(asked(self.spec, "a bulk action", &["count", "label", "plural"]))
    }
}

#[diagnostic::do_not_recommend]
impl<M: Model, G> FieldAction<M> for Action<M, FieldReady, (), G> {
    fn finished(self) -> Finished<M> {
        Finished(asked(self.spec, "a field's action", &["title", "label", "plural"]))
    }
}

/// `spec`, stopped at start when its question names a placeholder its kind doesn't fill
/// (`"Restock :titel?"`), which would show as written. Only the text's contents can tell, so
/// it is checked as the resource is listed, at start.
fn asked<M: Model>(spec: Spec<M>, kind: &str, fills: &[&str]) -> Spec<M> {
    if let Some(question) = &spec.confirm
        && let Some(name) = unfilled(question, fills)
    {
        panic!(
            "Navis: the action `{}` asks “{question}”, but `:{name}` names nothing; {kind}'s question may name :{}",
            spec.label,
            fills.join(", :")
        );
    }
    spec
}

/// The first placeholder of `question`, `:name` in any case, that isn't one of `fills`.
fn unfilled<'a>(question: &'a str, fills: &[&str]) -> Option<&'a str> {
    question.match_indices(':').find_map(|(at, _)| {
        let rest = &question[at + 1..];
        let end = rest
            .find(|c: char| !(c.is_ascii_alphabetic() || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        let known = name.is_empty() || fills.iter().any(|fill| fill.eq_ignore_ascii_case(name));
        (!known).then_some(name)
    })
}

#[cfg(test)]
mod tests {
    use super::unfilled;

    #[test]
    fn a_question_names_only_what_its_kind_fills() {
        let fills = ["title", "count"];
        assert_eq!(unfilled("Refund :title?", &fills), None);
        assert_eq!(unfilled(":Title, :COUNT of them at 10:30: sure?", &fills), None);
        assert_eq!(unfilled("Restock :titel?", &fills), Some("titel"));
        assert_eq!(unfilled("Archive :count :plural?", &fills), Some("plural"));
    }
}
