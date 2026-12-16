//! A field's kind and options, files, sections and columns, affix actions, and the checks a form
//! passes at start.

use std::borrow::Cow;

use super::*;
use crate::kind::{Fills, MarkdownKind, MinorMoneyKind, MoneyKind, TextareaKind};
use crate::value::{Choosable, Monetary, Textual, Tickable, Uploaded, WholeNumber};

impl<M: Model> FormSpec<M> {
    /// Stops at start when the input struct's field isn't text: the model's column may be.
    #[track_caller]
    fn markdown(&mut self) {
        let model = M::META.name;
        let spec = self.last();
        assert!(
            spec.field.kind == ValueShape::Text,
            "Navis: the form of `{model}` edits `{}` as markdown, which isn't text",
            spec.field.name
        );
        self.kind(Fills::new::<_, String>(MarkdownKind));
    }

    /// The field is edited as `kind` says. Markdown takes the form's whole width.
    ///
    /// # Panics
    ///
    /// At start, when the field is one the form draws in its own way: a file, a list, a map.
    #[track_caller]
    pub(super) fn kind(&mut self, kind: Fills) {
        let model = M::META.name;
        self.last().set_kind(kind, model);
    }

    /// Stops at start when the field isn't one or several of an enum's values.
    #[track_caller]
    fn searchable(&mut self) {
        let model = M::META.name;
        let spec = self.last();
        let choices = match &spec.field.kind {
            ValueShape::Choice(_) => true,
            ValueShape::List(item) => matches!(**item, ValueShape::Choice(_)),
            _ => false,
        };
        assert!(
            choices,
            "Navis: the form of `{model}` searches the values of `{}`, which isn't one of an enum's values",
            spec.field.name
        );
        spec.searchable = true;
        spec.layout = None;
    }

    /// Stops at start when the cursor starts in another field already.
    #[track_caller]
    fn autofocus(&mut self) {
        self.last().autofocus = true;
        check_autofocus(&self.fields, &format!("the form of `{}`", M::META.name));
    }

    /// Stops at start when the input struct's field holds neither a number nor text.
    #[track_caller]
    fn money(&mut self, currency: Currency) {
        let model = M::META.name;
        let spec = self.last();
        assert!(
            matches!(
                spec.field.kind,
                ValueShape::Integer | ValueShape::Number | ValueShape::Text
            ),
            "Navis: the form of `{model}` edits `{}` as money, which holds no number",
            spec.field.name
        );
        self.kind(Fills::new::<_, f64>(MoneyKind::new(currency)));
    }

    /// Stops at start when the input struct's field isn't a whole number.
    #[track_caller]
    fn money_minor(&mut self, currency: Currency) {
        let model = M::META.name;
        let spec = self.last();
        assert!(
            spec.field.kind == ValueShape::Integer,
            "Navis: the form of `{model}` keeps `{}` in a currency's smallest unit, which needs a whole number",
            spec.field.name
        );
        self.kind(Fills::new::<_, i64>(MinorMoneyKind::new(currency)));
    }

    /// Each field's name and its label in the reader's language, as the form shows it; a field of
    /// a has-many's rows is `lines.*.quantity`.
    pub(crate) fn labels(&self, names: &crate::i18n::Names<'_>) -> Vec<(Cow<'static, str>, Label)> {
        let own = self.fields.iter().map(|spec| {
            let label = Label {
                text: names.field(spec.field.name, spec.label.as_deref()),
                money: spec.money(),
            };
            (Cow::Borrowed(spec.field.name), label)
        });
        let of_rows = self.row_fields().flat_map(|(list, row)| {
            let columns = row.columns(names, &TimeZone::UTC).into_iter();
            columns.map(move |column| {
                let label = Label {
                    text: column.label,
                    money: column.money,
                };
                (Cow::Owned(format!("{list}.*.{}", column.name)), label)
            })
        });
        own.chain(of_rows).collect()
    }

    /// The money fields.
    pub(crate) fn money_fields(&self) -> Vec<Money> {
        self.fields.iter().filter_map(FieldSpec::money).collect()
    }

    /// Stops at start when the input struct has no field for `column`, or the field shows
    /// itself.
    #[track_caller]
    fn visible_when<T: Serialize>(&mut self, other: &'static str, value: T) {
        let model = M::META.name;
        let Some(other) = self
            .fields
            .iter()
            .map(|spec| spec.field.name)
            .find(|name| *name == other)
        else {
            panic!(
                "Navis: the form of `{model}` shows a field when `{other}` has a value, but its input struct has no `{other}`"
            );
        };
        let sent = match serde_json::to_value(&value) {
            Ok(serde_json::Value::Bool(flag)) => if flag { "1" } else { "0" }.to_owned(),
            Ok(serde_json::Value::String(text)) => text,
            Ok(other) => other.to_string(),
            Err(error) => {
                panic!("Navis: the form of `{model}` shows a field when `{other}` has a value it can't write: {error}")
            }
        };
        let spec = self.last();
        assert!(
            spec.field.name != other,
            "Navis: the form of `{model}` shows `{other}` only when `{other}` itself has a value"
        );
        match &mut spec.when {
            Some((field, values)) if *field == other => values.push(sent),
            when => *when = Some((other, vec![sent])),
        }
    }

    /// Stops at start when a [`FileKind::custom`] kind is neither a MIME type nor an extension:
    /// the type can't tell what a text holds.
    #[track_caller]
    fn accept(&mut self, kind: FileKind) {
        let model = M::META.name;
        let spec = self.last();
        if let FileKind::Custom(written) = &kind {
            assert!(
                FileKind::is_well_formed(written),
                "Navis: the form of `{model}` offers `{written}` on `{}`, which is neither a MIME type \
                 such as `application/x-foo` nor an extension such as `.foo`",
                spec.field.name
            );
        }
        spec.accept.push(kind);
    }

    /// Where each file field keeps its files; `slug` is the default directory.
    pub(crate) fn shelves(&self, slug: &str) -> Vec<upload::Shelf> {
        self.fields
            .iter()
            .filter(|spec| is_file(&spec.field.kind))
            .map(|spec| upload::Shelf {
                field: spec.field.name,
                disk: spec.disk.clone(),
                directory: spec.directory.clone().unwrap_or_else(|| slug.to_owned()),
            })
            .collect()
    }

    /// The input struct's lists and maps, which go into JSON columns. A list of files is not one,
    /// nor are the rows of a has-many.
    pub(crate) fn lists(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.fields
            .iter()
            .filter(|spec| spec.row.is_none())
            .filter(|spec| match &spec.field.kind {
                ValueShape::List(item) => **item != ValueShape::File,
                ValueShape::Map(_) => true,
                _ => false,
            })
            .map(|spec| spec.field.name)
    }

    /// The lists and maps a form edits, and how.
    pub(crate) fn list_shapes(&self) -> Vec<(&'static str, ListShape)> {
        self.fields
            .iter()
            .filter_map(|spec| {
                let shape = match &spec.row {
                    Some(row) => ListShape::Records {
                        key: row.key(),
                        flags: row.flags(),
                    },
                    None => list_shape(&spec.field.kind)?,
                };
                Some((spec.field.name, shape))
            })
            .collect()
    }

    /// The fields of several files.
    pub(crate) fn file_lists(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| matches!(&spec.field.kind, ValueShape::List(item) if **item == ValueShape::File))
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The fields a draft of the form never keeps in the session: a password, whatever it is
    /// drawn as, a field whose name says it holds a secret, and files.
    pub(crate) fn unkept_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| {
                let field = &spec.field;
                control(field) == Some("password") || crate::table::list::is_secret(field.name) || is_file(&field.kind)
            })
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The input struct's file fields, of one file or several.
    pub(crate) fn files(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.fields
            .iter()
            .filter(|spec| is_file(&spec.field.kind))
            .map(|spec| spec.field.name)
    }

    /// A block before the field named next; no field is being described after it.
    fn block(&mut self, block: crate::block::Block) {
        self.blocks.push(block);
        self.current = None;
    }

    /// Stops at start when a field spans more columns than its section has, `panel` being the
    /// panel's columns.
    pub(crate) fn check_columns(&self, panel: Columns, form: &str) {
        check_spans(
            &self.fields,
            self.sections.columns.map_or(panel.count(), Columns::count),
            form,
        );
    }

    /// A button in the box of the field being described, at its start when `prefix`.
    fn affix(&mut self, spec: Spec<M>, prefix: bool) {
        let field = self.last().field.name;
        self.affixes.push(Affix { field, prefix, spec });
    }

    /// The action at `slug` of the field `field`.
    pub(crate) fn affix_of(&self, field: &str, slug: &str) -> Option<&Spec<M>> {
        self.affixes
            .iter()
            .find(|affix| affix.field == field && affix.spec.slug() == slug)
            .map(|affix| &affix.spec)
    }

    /// The buttons in fields' boxes.
    pub(crate) fn affixes(&self) -> &[Affix<M>] {
        &self.affixes
    }

    /// Stops the application when the definition can't be shown as written. A section with no
    /// field doesn't compile: its cursor isn't one a form may end on.
    pub(crate) fn checked(self) -> Self {
        let model = M::META.name;
        check_controls(&self.fields, &format!("the form of `{model}`"));
        self.check_depends();
        self.check_rows();
        for (at, affix) in self.affixes.iter().enumerate() {
            let side = |prefix: bool| if prefix { "prefix" } else { "suffix" };
            assert!(
                !self.affixes[..at]
                    .iter()
                    .any(|other| other.field == affix.field && other.prefix == affix.prefix),
                "Navis: the field `{}` of `{model}`'s form has two {} actions; a box has room for one at each end",
                affix.field,
                side(affix.prefix)
            );
            let spec = self.fields.iter().find(|spec| spec.field.name == affix.field);
            // A box of the panel's own: the type's, or money's.
            let boxed = spec.is_some_and(|spec| {
                spec.kind_field.is_none()
                    && spec.kind.as_ref().is_none_or(|kind| kind.money.is_some())
                    && matches!(
                        control(&spec.field),
                        Some("text" | "number" | "date" | "datetime-local" | "time")
                    )
            });
            assert!(
                boxed,
                "Navis: the field `{}` of `{model}`'s form has an action, but it isn't a box to type in, which has room for its button",
                affix.field
            );
        }
        self
    }

    /// Each field takes the icons and colours of the values of the table's column of the same
    /// name.
    pub(crate) fn borrow_marks(mut self, columns: &[ColumnSpec<M>]) -> Self {
        for spec in &mut self.fields {
            if let Some(column) = columns.iter().find(|column| column.name == spec.field.name) {
                spec.marks = column.marks();
            }
        }
        self
    }

    /// Whether one of its fields holds a time.
    pub(crate) fn edits_times(&self) -> bool {
        self.fields.iter().any(|spec| {
            matches!(
                spec.field.kind,
                ValueShape::Moment | ValueShape::DateTime | ValueShape::Time
            )
        })
    }

    /// Each field and the kind it is read by.
    pub(crate) fn kinds(&self) -> Vec<(&'static str, Fills)> {
        kinds(&self.fields)
    }

    /// What the form's fields need before the input struct reads what was sent.
    pub(crate) fn shapes(&self) -> Shapes {
        Shapes {
            kinds: kinds(&self.fields),
            lists: self.list_shapes(),
            file_lists: self.file_lists(),
        }
    }

    /// What a record's page shows of the form, when the resource doesn't say: each field it
    /// draws, in its section and with its label and width, and the form's columns.
    pub(crate) fn entries(&self) -> (Option<Columns>, Vec<crate::record_view::EntrySpec>) {
        let entries = self
            .fields
            .iter()
            .filter_map(|spec| {
                let control = spec.control()?;
                Some(crate::record_view::EntrySpec {
                    span: spec.span,
                    wide: spec.wide || matches!(control, "rows" | "pairs"),
                    section: spec.section.clone(),
                    // A record's page draws the form's steps as tabs.
                    parts: Parts {
                        step: None,
                        tab: spec.parts.step.clone().or_else(|| spec.parts.tab.clone()),
                        fieldset: spec.parts.fieldset.clone(),
                    },
                    of_field: true,
                    ..crate::record_view::EntrySpec::named(spec.field.name, spec.label.clone())
                })
            })
            .collect();
        (self.sections.columns, entries)
    }

    /// What a Precognition request shows of `errors`; see [`validate_only`].
    pub(crate) fn validate_only(
        &self,
        errors: &laravel::validation::InvalidInput,
        only: &[String],
    ) -> laravel::validation::InvalidInput {
        validate_only(&self.fields, errors, only)
    }

    /// The names of the input struct's fields.
    pub(crate) fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.fields.iter().map(|spec| spec.field.name)
    }
}

impl<M: Model, C: Cursor, I> Form<M, C, I> {
    /// A block among the fields, before the field named next, in its section; at the form's
    /// end when none follows: `.field(Product::price).block(Callout::new("Prices include
    /// tax")).field(Product::stock)`. A field's options don't follow it: name a field first.
    /// Only a resource's form shows blocks; an action's says it in a field's `.helper(..)`.
    #[must_use]
    pub fn block(mut self, block: impl Into<crate::block::Block>) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.spec.block(block.into());
        Form::at(self.spec)
    }
}

impl<M: Model, C, I> Form<M, C, I> {
    /// Edits the text in a box of several lines that grows with it.
    #[must_use]
    pub fn textarea(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Textual,
    {
        self.spec.kind(Fills::new::<_, String>(TextareaKind::new(4)));
        self
    }

    /// Edits the field as `kind` says: the control it is edited with, what the control starts
    /// with and how what was sent is read, before the input struct reads it. The options
    /// `.textarea()`, `.markdown()`, `.money(..)` and `.money_minor(..)` are kinds too, and a
    /// plugin adds its own ([`FieldKind`](crate::kind::FieldKind)). On a field of a type the kind
    /// doesn't edit it doesn't compile.
    ///
    /// # Panics
    ///
    /// At start, when the field is a file, a list or a map, which the form draws in its own way.
    #[must_use]
    #[track_caller]
    pub fn kind<K>(mut self, kind: K) -> Self
    where
        C: FieldCursor,
        K: crate::kind::FieldKind<C::Value>,
    {
        self.spec.kind(Fills::new::<K, C::Value>(kind));
        self
    }

    /// Edits the text as markdown: a box with buttons for bold, links, lists and the rest, their
    /// keys (Ctrl+B, Ctrl+I, Ctrl+K), and a preview of how it reads. The field takes the form's
    /// whole width.
    ///
    /// # Panics
    ///
    /// At start, when the input struct's field isn't text: a field named by the model's column
    /// is saved through the input struct, whose field may be of another type.
    #[must_use]
    #[track_caller]
    pub fn markdown(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Textual,
    {
        self.spec.markdown();
        self
    }

    /// Picks the field's value in a list with a search box, as a select of more than ten values
    /// is anyway; a list of an enum's values, ticked in boxes up to seven, becomes such a list
    /// too.
    ///
    /// # Panics
    ///
    /// At start, when the field isn't one or several of an enum's values: an enum carries no
    /// mark of its own in its type.
    #[must_use]
    #[track_caller]
    pub fn searchable(mut self) -> Self
    where
        C: FieldCursor,
    {
        self.spec.searchable();
        self
    }

    /// Shows the field's choices as a list of radio buttons, all in sight, instead of a select:
    ///
    /// ```ignore
    /// form.field(Order::status).radio()
    /// ```
    ///
    /// An `Option` starts with "None", which leaves the field empty. After
    /// [`kind`](Self::kind) it lays out the fixed choices of a kind that draws
    /// [`Control::select`](crate::kind::Control::select).
    ///
    /// # Panics
    ///
    /// At start, when the field is neither an enum's value nor of a kind with fixed choices: an
    /// enum carries no mark of its own in its type. A list, a file or a relation doesn't
    /// compile.
    #[must_use]
    pub fn radio(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Choosable,
    {
        self.spec.last().lay_out(ChoiceLayout::Radio);
        self
    }

    /// Shows the field's choices as a row of buttons, the chosen one pressed, for a few short
    /// ones; they wrap when the row is too narrow. Takes the same fields as
    /// [`radio`](Self::radio).
    ///
    /// ```ignore
    /// form.field(Product::status).buttons()
    /// ```
    ///
    /// # Panics
    ///
    /// At start, as [`radio`](Self::radio).
    #[must_use]
    pub fn buttons(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Choosable,
    {
        self.spec.last().lay_out(ChoiceLayout::Buttons);
        self
    }

    /// Ticks a list of an enum's values in boxes, however many the enum has; without it a list
    /// of more than seven values is a select with search.
    ///
    /// ```ignore
    /// form.field(Product::finishes).checkboxes()
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when the list holds no enum's values. A field of one value doesn't compile.
    #[must_use]
    pub fn checkboxes(mut self) -> Self
    where
        C: FieldCursor,
        C::Value: Tickable,
    {
        self.spec.last().lay_out(ChoiceLayout::Checkboxes);
        self
    }

    /// Offers these texts in the box as the user types; any other may still be typed.
    ///
    /// ```ignore
    /// form.field(Customer::city).suggestions(["Odesa", "Gdansk", "Rotterdam"])
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when the field isn't edited in a box of one line of text, such as after
    /// [`textarea`](Self::textarea).
    #[must_use]
    pub fn suggestions<S: Into<String>>(mut self, texts: impl IntoIterator<Item = S>) -> Self
    where
        C: FieldCursor,
        C::Value: Textual,
    {
        self.spec.last().suggestions = texts.into_iter().map(Into::into).collect();
        self
    }

    /// Starts the cursor in the field when the form opens, on its page or in a dialog. A form
    /// sent back with what is wrong leads to its first mistake instead.
    ///
    /// # Panics
    ///
    /// At start, when the form starts the cursor in another field already.
    #[must_use]
    #[track_caller]
    pub fn autofocus(mut self) -> Self
    where
        C: FieldCursor,
    {
        self.spec.autofocus();
        self
    }

    /// Gives the field the form's whole width.
    #[must_use]
    pub fn wide(mut self) -> Self
    where
        C: FieldCursor,
    {
        self.spec.last().wide = true;
        self
    }

    /// How many of its section's columns the field takes, `.span(Columns::Two)`; one by
    /// default. `.span(Span::Full)`, or [`wide`](Self::wide), takes them all, however many
    /// there are.
    ///
    /// # Panics
    ///
    /// At start, when the field spans more columns than its section has.
    #[must_use]
    pub fn span(mut self, span: impl Into<crate::Span>) -> Self
    where
        C: FieldCursor,
    {
        let field = self.spec.last();
        span.into().apply(&mut field.span, &mut field.wide);
        self
    }

    /// Edits an amount of money in `currency`, such as [`Currency::USD`], with its code
    /// beside the box. The field holds the amount: a number, or text a decimal is read from.
    ///
    /// # Panics
    ///
    /// At start, when the input struct's field holds neither a number nor text.
    #[must_use]
    #[track_caller]
    pub fn money(mut self, currency: Currency) -> Self
    where
        C: FieldCursor,
        C::Value: Monetary,
    {
        self.spec.money(currency);
        self
    }

    /// Edits money the field keeps in the currency's smallest unit, such as cents: the user
    /// types `19.99` and the field gets `1999`; yen have no smaller unit, so `500` stays `500`.
    ///
    /// # Panics
    ///
    /// At start, when the input struct's field isn't a whole number.
    #[must_use]
    #[track_caller]
    pub fn money_minor(mut self, currency: Currency) -> Self
    where
        C: FieldCursor,
        C::Value: WholeNumber,
    {
        self.spec.money_minor(currency);
        self
    }

    /// Shows the field only while another field holds `value`: a box ticked (`true`), a choice
    /// made (`Status::Draft`), a word typed. Called again for the same field, any of the values
    /// shows it. While hidden the field isn't sent, and a value sent for it anyway is dropped
    /// before the input struct reads it, so the struct must let it be missing: a `Sometimes`,
    /// which keeps the record's value, or an `Option`, which writes it empty, with a rule such
    /// as `required_if` when it is needed once shown. The other field is named as
    /// [`field`](Self::field) names one: a column of the model or a field of the input struct,
    /// on an action's form a field of the action's input struct.
    ///
    /// ```ignore
    /// form.field(Product::released_on).visible_when(Product::status, Status::Active)
    /// ```
    ///
    /// # Panics
    ///
    /// When the input struct has no field for that column, or the field shows itself.
    #[must_use]
    #[track_caller]
    pub fn visible_when<X, K, T>(mut self, field: X, value: T) -> Self
    where
        C: FieldCursor,
        X: FieldOf<M, I, K, Cursor = OnField<T>>,
        T: Serialize,
    {
        let (other, _) = self.spec.name_of(field);
        self.spec.visible_when(other, value);
        self
    }

    /// The disk a file field keeps its files on. `public` by default, whose files the
    /// application serves at `/storage`. A file field is named through the input struct, whose
    /// field holds the `UploadedFile`: `.field(StoreProduct::photo).disk("s3")`.
    #[must_use]
    #[track_caller]
    pub fn disk(mut self, disk: impl Into<String>) -> Self
    where
        C: FieldCursor,
        C::Value: Uploaded,
    {
        self.spec.last().disk = disk.into();
        self
    }

    /// The directory on the disk a file field keeps its files in. The resource's address, such
    /// as `products`, by default.
    #[must_use]
    #[track_caller]
    pub fn directory(mut self, directory: impl Into<String>) -> Self
    where
        C: FieldCursor,
        C::Value: Uploaded,
    {
        self.spec.last().directory = Some(directory.into());
        self
    }

    /// The kind of file the browser offers to choose, such as [`FileKind::Image`]; called again,
    /// any of the kinds. It only helps the user pick: the input struct's rules decide what is
    /// accepted.
    ///
    /// ```ignore
    /// form.field(StoreProduct::manual).accept(FileKind::Pdf).accept(FileKind::custom(".docx"))
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when a [`FileKind::custom`] kind is neither a MIME type nor an extension.
    #[must_use]
    #[track_caller]
    pub fn accept(mut self, kind: FileKind) -> Self
    where
        C: FieldCursor,
        C::Value: Uploaded,
    {
        self.spec.accept(kind);
        self
    }

    /// A button at the end of the field's box that runs `action` on the form as it is now,
    /// such as one that generates a code. Its [`Filled::set`](crate::Filled::set) fills fields of
    /// the form, which the user then saves or not; with the script the form changes in place,
    /// without it the form is sent and comes back with the values and what the user typed. The
    /// action runs with [`Action::run_form`](crate::Action::run_form) and is allowed as the form is: by the policy's
    /// `update` for the record, or its `create` in the form for a new record. An action that
    /// names its own `.policy(..)` is allowed by it for a record being edited, and in the form
    /// for a new record only with [`Action::policy_for_new`](crate::Action::policy_for_new) as well, which `create` and it
    /// must both allow. The form for a new record has no record yet, so the action's
    /// [`allowed`](crate::Action::allowed), asked of a record, isn't asked there; those two are.
    #[must_use]
    pub fn suffix_action<A>(mut self, action: A) -> Self
    where
        A: FieldAction<M>,
        C: FieldCursor,
        I: ResourceForm,
    {
        self.spec.affix(action.finished().0, false);
        self
    }

    /// A button at the start of the field's box that runs `action`; see
    /// [`suffix_action`](Self::suffix_action).
    #[must_use]
    pub fn prefix_action<A>(mut self, action: A) -> Self
    where
        A: FieldAction<M>,
        C: FieldCursor,
        I: ResourceForm,
    {
        self.spec.affix(action.finished().0, true);
        self
    }

    /// Starts a step at the field named next; it runs to the next step or the form's end. The
    /// form for a new record shows one step at a time, "Next" checking the step's fields
    /// first; the form for a record, which may be changed anywhere, shows its steps as tabs.
    /// A field follows it: a step with nothing in it doesn't compile.
    ///
    /// ```ignore
    /// form.step("Customer").field(Order::customer)
    ///     .step("Delivery").description("Where it goes.").field(Order::address)
    /// ```
    #[must_use]
    pub fn step(mut self, label: impl Into<String>) -> Form<M, OnStep, I>
    where
        C: StartsStep,
    {
        self.spec.sections.start_step(label.into());
        Form::at(self.spec)
    }

    /// Starts a tab at the field named next; it runs to the next tab, the next step or the
    /// form's end. One tab shows at a time; fields before the first tab show above them. A
    /// field follows it: a tab with nothing in it doesn't compile.
    ///
    /// ```ignore
    /// form.field(Product::name)
    ///     .tab("Pricing").icon(Icon::Tag).field(Product::price_cents)
    ///     .tab("Shipping").field(Product::weight_grams)
    /// ```
    #[must_use]
    pub fn tab(mut self, label: impl Into<String>) -> Form<M, OnTab, I>
    where
        C: StartsTab,
    {
        self.spec.sections.start_tab(label.into());
        Form::at(self.spec)
    }

    /// The icon of the tab or the step just started.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self
    where
        C: TabCursor,
    {
        self.spec.sections.icon(icon);
        self
    }

    /// Starts a section at the field named next; it runs to the next section, tab or step, or
    /// the form's end. A field follows it: a section with no field doesn't compile, at the
    /// form's end or before another section.
    #[must_use]
    pub fn section(mut self, heading: impl Into<String>) -> Form<M, OnSection, I>
    where
        C: StartsSection,
    {
        self.spec.sections.start(heading.into());
        Form::at(self.spec)
    }

    /// Lets the user fold the section just started.
    #[must_use]
    pub fn collapsible(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.spec.sections.fold(false);
        self
    }

    /// Folds the section just started until the user opens it; it opens by itself when one
    /// of its fields has an error.
    #[must_use]
    pub fn collapsed(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.spec.sections.fold(true);
        self
    }

    /// Puts the heading and the description of the section just started beside its fields.
    #[must_use]
    pub fn aside(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.spec.sections.set_aside();
        self
    }

    /// Boxes the fields from the one named next under `legend`; the box runs to the next
    /// fieldset, section, tab or step, or the form's end. A field follows it.
    ///
    /// ```ignore
    /// form.section("Pricing")
    ///     .field(Product::price_cents)
    ///     .fieldset("Discount").columns(Columns::Two)
    ///     .field(Product::discount_percent)
    ///     .field(Product::discount_until)
    /// ```
    #[must_use]
    pub fn fieldset(mut self, legend: impl Into<String>) -> Form<M, OnFieldset, I>
    where
        C: StartsFieldset,
    {
        self.spec.sections.start_fieldset(legend.into());
        Form::at(self.spec)
    }

    /// A line under the heading of the section or the name of the step just started.
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self
    where
        C: TakesDescription,
    {
        self.spec.sections.describe(text.into());
        self
    }

    /// How many columns the fields are laid out in: the form's, before its first field, the
    /// section's, right after [`section`](Self::section), or the fieldset's, right after
    /// [`fieldset`](Self::fieldset). The panel's
    /// [`form_columns`](crate::Panel::form_columns) otherwise. After a field it doesn't compile:
    /// a field takes [`span`](Self::span) or [`wide`](Self::wide).
    ///
    /// ```ignore
    /// form.columns(Columns::One)                               // this form
    ///     .section("Price and stock").columns(Columns::Three)  // this section
    /// ```
    #[must_use]
    pub fn columns(mut self, columns: Columns) -> Self
    where
        C: TakesColumns,
    {
        self.spec.sections.columns(columns);
        self
    }
}
