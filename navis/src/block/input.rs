//! A form of the application's own input struct on a page: InputForm and its fields.

use std::marker::PhantomData;

use super::*;
pub use crate::action::kind::NotRun;
use crate::form::ChoiceLayout;
use crate::form::cursor::{
    Complete, Cursor, FieldCursor, NoItem, OnField, OnFieldset, OnSection, OnStep, OnTab, SectionCursor,
    StartsFieldset, StartsSection, StartsStep, StartsTab, TabCursor, TakesColumns, TakesDescription,
};
use crate::value::{Choosable, Textual, Tickable};

/// A form of the page's own, of the fields of the input struct `T`, and the handler that takes
/// what it sends, checked by `T`'s rules first, with what is wrong shown under its fields:
///
/// ```ignore
/// InputForm::new().run(send_message).field(CustomerMessage::body).textarea()
/// ```
///
/// `T` is the handler's last argument, so the form doesn't name it. `.fill(&settings)` starts
/// from the values of anything with fields of the same names, such as a model.
///
/// `C` is the item the chain is on, as on a resource's [`Form`](crate::Form)
/// ([`form::cursor`](crate::form::cursor)): a field's options exist only right after a field,
/// `.textarea()` only after a field of text, and a section's options only right after the
/// section. A section with no field after it doesn't compile.
///
/// `R` is what it does with what is chosen in it: [`NotRun`] from [`new`](Self::new), [`Runs`]
/// after [`run`](Self::run), [`Filters`] after [`filters`](Self::filters). A page takes only a form
/// that has one of the two.
#[must_use]
pub struct InputForm<T, C = NoItem, R = Runs> {
    form: crate::form::PageForm,
    settings: Block,
    /// The input struct and the item the chain is on: markers, nothing at run time.
    input: PhantomData<fn() -> (T, C)>,
    /// Whether it has its handler: a marker too.
    handler: PhantomData<fn() -> R>,
}

/// A page's form given its handler: [`InputForm::run`].
pub struct Runs;

/// A page's form that filters the page: [`InputForm::filters`].
pub struct Filters;

/// A page's form that takes what it sends: the state a page takes a form in.
#[diagnostic::on_unimplemented(
    message = "a page's form needs its handler, `.run(..)`, but this one is `{Self}`",
    label = "a form without `.run(..)`",
    note = "a form that filters the page has `.filters(&values)` in its place",
    note = "give it the handler that takes what it sends: `InputForm::new().run(save)`, with `async fn save(cx: PageContext<User>, input: Settings) -> navis::Result<Done>`; without one the form accepts nothing"
)]
pub trait HasRun {}

#[diagnostic::do_not_recommend]
impl HasRun for Runs {}

#[diagnostic::do_not_recommend]
impl HasRun for Filters {}

/// A page's form that has no handler yet: the state [`InputForm::run`] and
/// [`InputForm::filters`] take a form in.
#[diagnostic::on_unimplemented(
    message = "a page's form takes one `.run(..)` or `.filters(..)`, but this one has its own already",
    label = "a second `.run(..)` or `.filters(..)`",
    note = "a form runs one handler; to do two things on a send, call both from one `async fn`",
    note = "a form that filters the page runs none: the page's function takes what is chosen as `Query<..>`"
)]
pub trait TakesHandler {}

#[diagnostic::do_not_recommend]
impl TakesHandler for NotRun {}

// `new` is on `InputForm<T>`, the type a form has once it runs, so `InputForm::<Message>::new()`
// names the input struct as it did before the handler's state; the form it gives has none yet.
impl<T: serde::de::DeserializeOwned> InputForm<T> {
    /// The form of `T`'s fields, empty; `.run(save)` gives it its handler and `T`. A page takes
    /// the form only after `.run(..)`: one without a handler doesn't compile.
    pub fn new() -> InputForm<T, NoItem, NotRun> {
        InputForm {
            form: crate::form::PageForm::of::<T>(),
            settings: Block::new("input-form"),
            input: PhantomData,
            handler: PhantomData,
        }
    }
}

impl<T, C, R> InputForm<T, C, R> {
    conditional!();

    /// The same form, its chain on the item `D`, with or without its handler, as `S` says.
    #[inline]
    fn at<D, S>(self) -> InputForm<T, D, S> {
        InputForm {
            form: self.form,
            settings: self.settings,
            input: PhantomData,
            handler: PhantomData,
        }
    }
}

impl<T, C: Cursor, R> InputForm<T, C, R> {
    /// A setting of the whole form: `set` changes it, and the chain leaves the item it was on.
    #[inline]
    fn setting(mut self, set: impl FnOnce(&mut crate::form::PageForm)) -> InputForm<T, C::Settled, R> {
        set(&mut self.form);
        self.at()
    }

    /// The handler that takes what the form sends: an `async fn` whose arguments are
    /// extractors, such as `RecordContext<User, Customer>` or `Inject<Mailer>`, and last the
    /// input struct `T`, returning `navis::Result<Done>`. The form's fields are `T`'s.
    ///
    /// A page may have several forms, each with its handler: a form sends its handler's name,
    /// and only its own fields show what is wrong with what it sent.
    ///
    /// A form runs one handler: a second `.run(..)` doesn't compile.
    pub fn run<F, Args>(self, handler: F) -> InputForm<T, C::Settled, Runs>
    where
        R: TakesHandler,
        F: crate::page::SubmitHandler<Args, Input = T> + Clone + Sync,
    {
        let key = handler_key(std::any::type_name::<F>());
        self.setting(|form| {
            form.run = Some(std::sync::Arc::new(move |parts, request| {
                handler.clone().call(parts, request)
            }));
            form.check = Some(F::check());
            form.key = Some(key);
        })
        .at()
    }

    /// A form that filters the page, in the place of one that runs a handler: what is chosen goes
    /// into the page's address, `?period=week`, where the page's function and its
    /// [`Live`](super::Live) blocks read it as the framework's `Query<..>`. So a link and the back
    /// button keep it.
    ///
    /// `values` are the ones the page was given, which the form shows; its fields are those of
    /// their `#[laravel::query]` struct:
    ///
    /// ```ignore
    /// #[laravel::query]
    /// #[derive(serde::Serialize, navis::Fields)]
    /// pub struct SalesPeriod {
    ///     #[default = Period::Month]
    ///     pub period: Period,
    /// }
    ///
    /// #[navis::page(dashboard)]
    /// async fn home(_cx: PageContext<User>, Query(chosen): Query<SalesPeriod>) -> navis::Result<Page> {
    ///     Ok(Page::new("Today").add(InputForm::new().filters(&chosen).field(SalesPeriod::period).buttons()))
    /// }
    /// ```
    ///
    /// With the script a change applies at once, in place; without it the form has an "Apply"
    /// button. While something is chosen, "Reset" goes back to the struct's defaults.
    ///
    /// Give every field a fallback, `#[default]`, `#[default = ..]` or an `Option`: the framework
    /// then reads a missing or a wrong value in the address as that, so no address breaks the
    /// page. A field without one answers such an address with a 400, the page's plain address too.
    ///
    /// # Panics
    ///
    /// In a debug build, when a field has no fallback; a release build logs it. When the page is
    /// drawn, if a field can't stand in an address: a file, a password, or a moment
    /// (`Timestamp`), for which a filter takes a `Date`.
    #[track_caller]
    pub fn filters(self, values: &T) -> InputForm<T, C::Settled, Filters>
    where
        R: TakesHandler,
        T: laravel::http::QueryInput + serde::de::DeserializeOwned + serde::Serialize,
    {
        let defaults = serde_json::from_value::<T>(Value::Object(Map::new()));
        if let Err(error) = &defaults {
            super::mistake(&format!(
                "Navis: a filter of `{}` has no fallback ({error}); give it `#[default]`, `#[default = ..]` or an `Option`",
                std::any::type_name::<T>()
            ));
        }
        let defaults = defaults.ok().and_then(|defaults| serde_json::to_value(defaults).ok());
        let mut set = self.fill(values);
        let chosen = Some(Value::Object(set.form.values.clone())) != defaults;
        set.form.filters = Some(crate::form::Filtering { chosen });
        set.form.key = Some("filters".to_owned());
        set.settings.kind = "filters-form";
        set.at()
    }

    /// The values it starts from, by field name: a model, an input struct or a map.
    ///
    /// # Panics
    ///
    /// When `values` doesn't serialize to a map of fields.
    #[track_caller]
    pub fn fill(self, values: impl serde::Serialize) -> InputForm<T, C::Settled, R> {
        let Ok(Value::Object(values)) = serde_json::to_value(values) else {
            panic!("Navis: a form is filled from something with fields, such as a struct");
        };
        self.setting(|form| form.values = values)
    }

    /// The text of its button, `Save` by default; `Apply` on one that filters the page.
    pub fn submit_label(self, text: impl Into<String>) -> InputForm<T, C::Settled, R> {
        let text = text.into();
        self.setting(|form| form.submit = Some(text))
    }
}

impl<T, C: Cursor> InputForm<T, C, Runs> {
    /// Whether its fields are checked as they are filled in, as
    /// [`Form::precognitive`](crate::Form::precognitive) says of a resource's form; the panel's
    /// [`precognitive`](crate::Panel::precognitive) otherwise. After [`run`](Self::run): a form
    /// that filters the page has nothing to check.
    pub fn precognitive(self, on: bool) -> InputForm<T, C::Settled, Runs> {
        self.setting(|form| form.precognitive = Some(on))
    }
}

impl<T, C, R> InputForm<T, C, R> {
    /// Names the field the options after it describe: `.field(Message::body).textarea()`.
    /// `#[derive(navis::Fields)]` on the input struct gives its fields these names, so a field
    /// of another struct doesn't compile. It takes a section started before it.
    pub fn field<V>(mut self, field: InputField<T, V>) -> InputForm<T, OnField<V>, R> {
        self.form.select(field.name, std::any::type_name::<T>());
        self.at()
    }

    /// Starts a step at the field named next; it runs to the next step or the form's end. The
    /// form shows one step at a time, "Next" checking the step's fields first, as
    /// [`Form::step`](crate::Form::step) does. A field follows it.
    pub fn step(mut self, label: impl Into<String>) -> InputForm<T, OnStep, R>
    where
        C: StartsStep,
    {
        self.form.sections.start_step(label.into());
        self.at()
    }

    /// Starts a tab at the field named next; it runs to the next tab, the next step or the
    /// form's end, as [`Form::tab`](crate::Form::tab) does. A field follows it.
    pub fn tab(mut self, label: impl Into<String>) -> InputForm<T, OnTab, R>
    where
        C: StartsTab,
    {
        self.form.sections.start_tab(label.into());
        self.at()
    }

    /// The icon of the tab or the step just started.
    pub fn icon(mut self, icon: crate::Icon) -> Self
    where
        C: TabCursor,
    {
        self.form.sections.icon(icon);
        self
    }

    /// Starts a section at the field named next, under this heading. A field follows it: a
    /// section with no field doesn't compile, at the form's end or before another section.
    pub fn section(mut self, heading: impl Into<String>) -> InputForm<T, OnSection, R>
    where
        C: StartsSection,
    {
        self.form.sections.start(heading.into());
        self.at()
    }

    /// Lets the user fold the section just started.
    pub fn collapsible(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.form.sections.fold(false);
        self
    }

    /// Folds the section just started until the user opens it; it opens by itself when one
    /// of its fields has an error.
    pub fn collapsed(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.form.sections.fold(true);
        self
    }

    /// Puts the heading and the description of the section just started beside its fields.
    pub fn aside(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.form.sections.set_aside();
        self
    }

    /// Boxes the fields from the one named next under `legend`, as
    /// [`Form::fieldset`](crate::Form::fieldset) does. A field follows it.
    pub fn fieldset(mut self, legend: impl Into<String>) -> InputForm<T, OnFieldset, R>
    where
        C: StartsFieldset,
    {
        self.form.sections.start_fieldset(legend.into());
        self.at()
    }

    /// How many columns its fields are laid out in: the form's, before its first field, the
    /// section's, right after [`section`](Self::section), or the fieldset's, right after
    /// [`fieldset`](Self::fieldset). The panel's otherwise. After a field
    /// it doesn't compile: a field takes [`span`](Self::span) or [`wide`](Self::wide).
    pub fn columns(mut self, columns: crate::Columns) -> Self
    where
        C: TakesColumns,
    {
        self.form.sections.columns(columns);
        self
    }

    /// A line under the heading of the section or the name of the step just started.
    pub fn description(mut self, text: impl Into<String>) -> Self
    where
        C: TakesDescription,
    {
        self.form.sections.describe(text.into());
        self
    }

    /// The field's label, in place of its name in words.
    pub fn label(mut self, text: impl Into<String>) -> Self
    where
        C: FieldCursor,
    {
        self.form.last().label = Some(text.into());
        self
    }

    /// A line of help under the field.
    pub fn helper(mut self, text: impl Into<String>) -> Self
    where
        C: FieldCursor,
    {
        self.form.last().helper = Some(text.into());
        self
    }

    /// What the empty field shows.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self
    where
        C: FieldCursor,
    {
        self.form.last().placeholder = Some(text.into());
        self
    }

    /// Edits the text in a box of several lines.
    pub fn textarea(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Textual,
    {
        let input = self.form.input;
        self.form.last().set_kind(
            crate::kind::Fills::new::<_, String>(crate::kind::TextareaKind::new(4)),
            input,
        );
        self
    }

    /// Edits the field as `kind` says, as a resource's
    /// [`Form::kind`](crate::Form::kind) does. On a field of a type the kind doesn't edit it
    /// doesn't compile.
    ///
    /// # Panics
    ///
    /// When the field is a file, a list or a map, which the form draws in its own way.
    #[track_caller]
    pub fn kind<K>(mut self, kind: K) -> Self
    where
        C: FieldCursor,
        K: crate::kind::FieldKind<C::Value>,
    {
        let input = self.form.input;
        self.form
            .last()
            .set_kind(crate::kind::Fills::new::<K, C::Value>(kind), input);
        self
    }

    /// Shows the field's choices as a list of radio buttons, as a resource's
    /// [`Form::radio`](crate::Form::radio) does.
    ///
    /// # Panics
    ///
    /// When the page is drawn, if the field is neither an enum's value nor of a kind with fixed
    /// choices.
    pub fn radio(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Choosable,
    {
        self.form.last().lay_out(ChoiceLayout::Radio);
        self
    }

    /// Shows the field's choices as a row of buttons, as a resource's
    /// [`Form::buttons`](crate::Form::buttons) does.
    ///
    /// # Panics
    ///
    /// When the page is drawn, as [`radio`](Self::radio).
    pub fn buttons(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Choosable,
    {
        self.form.last().lay_out(ChoiceLayout::Buttons);
        self
    }

    /// Ticks a list of an enum's values in boxes, however many the enum has, as a resource's
    /// [`Form::checkboxes`](crate::Form::checkboxes) does.
    ///
    /// # Panics
    ///
    /// When the page is drawn, if the list holds no enum's values.
    pub fn checkboxes(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Tickable,
    {
        self.form.last().lay_out(ChoiceLayout::Checkboxes);
        self
    }

    /// Offers these texts in the box as the user types; any other may still be typed.
    ///
    /// # Panics
    ///
    /// When the page is drawn, if the field isn't edited in a box of one line of text.
    pub fn suggestions<S: Into<String>>(mut self, texts: impl IntoIterator<Item = S>) -> Self
    where
        C: FieldCursor,
        C::Value: Textual,
    {
        self.form.last().suggestions = texts.into_iter().map(Into::into).collect();
        self
    }

    /// Starts the cursor in the field when the page opens. A form sent back with what is wrong
    /// doesn't take the cursor from its mistakes.
    ///
    /// # Panics
    ///
    /// When the form starts the cursor in another field already.
    #[track_caller]
    pub fn autofocus(mut self) -> Self
    where
        C: FieldCursor,
    {
        self.form.autofocus();
        self
    }

    /// The field takes the form's whole width.
    pub fn wide(mut self) -> Self
    where
        C: FieldCursor,
    {
        self.form.last().wide = true;
        self
    }

    /// The field takes this many of its section's columns, `.span(Columns::Two)`;
    /// `.span(Span::Full)`, or [`wide`](Self::wide), takes them all.
    ///
    /// # Panics
    ///
    /// When the page is drawn, if the field spans more columns than its section has: the
    /// panel's columns, which a form that sets none takes, are known only then.
    pub fn span(mut self, span: impl Into<crate::Span>) -> Self
    where
        C: FieldCursor,
    {
        let field = self.form.last();
        span.into().apply(&mut field.span, &mut field.wide);
        self
    }
}

impl<T, C, R> InputForm<T, C, R> {
    /// The form known by `key` among the page's forms, in place of its handler's name: the
    /// panel's own forms, whose handlers are generic and name no function of their own.
    pub(crate) fn named(mut self, key: &str) -> Self {
        self.form.key = Some(key.to_owned());
        self
    }

    /// Its button drawn as `look`: a form of the panel's own beside one that matters more.
    pub(crate) fn submit_look(mut self, look: crate::Look) -> Self {
        self.settings.set("submit_look", look.as_str());
        self
    }

    /// The form as a block that posts to `action`, a route of the panel's own, with no handler of
    /// a page, its button drawn as `look`: a form of the pages before signing in.
    pub(crate) fn posting_to(self, action: &str, look: crate::Look) -> Block {
        let mut block = self.settings;
        block.set("action", action);
        block.set("submit_look", look.as_str());
        block.form = Some(std::sync::Arc::new(self.form));
        block
    }
}

/// A field of an input struct `T`, holding a `V`, by its name: what `#[derive(navis::Fields)]`
/// gives the struct, as `Message::body`, for [`InputForm::field`] and a resource's
/// [`Form::field`](crate::Form::field).
pub struct InputField<T, V> {
    name: &'static str,
    of: std::marker::PhantomData<fn() -> (T, V)>,
}

impl<T, V> InputField<T, V> {
    /// The field named `name`; what `#[derive(navis::Fields)]` writes.
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            of: std::marker::PhantomData,
        }
    }

    /// The field's name in the input struct.
    pub(crate) const fn name(self) -> &'static str {
        self.name
    }
}

impl<T, V> Clone for InputField<T, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, V> Copy for InputField<T, V> {}

impl<T: serde::de::DeserializeOwned> Default for InputForm<T, NoItem, NotRun> {
    fn default() -> Self {
        InputForm::new()
    }
}

impl<T, C: Complete, R: HasRun> From<InputForm<T, C, R>> for Block {
    fn from(form: InputForm<T, C, R>) -> Self {
        let mut block = form.settings;
        block.form = Some(std::sync::Arc::new(form.form));
        block
    }
}
