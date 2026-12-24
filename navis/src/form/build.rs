//! Building a form: where it opens, its fields, pickers and labels, and which form shows a field.

use super::*;
use crate::page::PageContext;
use crate::user::PanelUser;

impl<M: Model> FormSpec<M> {
    /// The form generated from the input struct's fields, of the structs `inputs` names by type
    /// name. The key of a listed belongs-to is labelled by its relation: `author_id` reads
    /// "Author".
    pub(crate) fn generated(
        fields: Vec<Field>,
        relations: Option<Vec<RelationSpec>>,
        inputs: Vec<&'static str>,
    ) -> Self {
        let relation_label = |name: &str| {
            relations.iter().flatten().find_map(|relation| match relation.kind {
                RelationKind::BelongsTo { foreign_key, .. } if foreign_key == name => Some(words(relation.name)),
                RelationKind::MorphTo { id_column, .. } if id_column == name => Some(words(relation.name)),
                _ => None,
            })
        };
        let fields = fields
            .into_iter()
            .map(|field| {
                let label = relation_label(field.name);
                FieldSpec::of(field, label)
            })
            .collect();
        let fields = with_morphs(fields, relations.as_deref().unwrap_or_default());
        Self {
            fields,
            blocks: Vec::new(),
            current: None,
            sections: Sections::default(),
            creatable: None,
            editable: None,
            click_away: None,
            unsaved: None,
            precognitive: None,
            create_in: Place::Page,
            edit_in: Place::Page,
            window: None,
            after_create: None,
            after_update: None,
            create_another: true,
            affixes: Vec::new(),
            relations,
            inputs,
            create_only: Vec::new(),
            edit_only: Vec::new(),
        }
    }

    /// The form as the resource leaves it, with what it says of a morph-to's field said of both the
    /// fields that hold it: who gets it, when it shows, and in which of the forms.
    pub(super) fn with_whole_morphs(mut self) -> Self {
        for (at, kind) in self.morphs() {
            let Some(kind) = self.fields.iter().position(|spec| spec.field.name == kind) else {
                continue;
            };
            let key = &self.fields[at];
            let (label, when, per_form) = (key.label.clone(), key.when.clone(), key.per_form);
            let spec = &mut self.fields[kind];
            (spec.label, spec.when, spec.per_form) = (label, when, per_form);
        }
        self
    }

    /// Where the field of each morph-to's key is, and the field of what its record is.
    fn morphs(&self) -> Vec<(usize, &'static str)> {
        let kind = |spec: &FieldSpec| spec.kind_field.map(|kind| kind.name);
        self.fields
            .iter()
            .enumerate()
            .filter_map(|(at, spec)| Some((at, kind(spec)?)))
            .collect()
    }

    /// The two fields of each morph-to: of what its record is, and of its key.
    pub(crate) fn morph_fields(&self) -> Vec<(&'static str, &'static str)> {
        let morphs = self.morphs().into_iter();
        morphs.map(|(at, kind)| (kind, self.fields[at].field.name)).collect()
    }

    /// The field of this name.
    pub(super) fn spec_of(&self, name: &str) -> Option<&FieldSpec> {
        self.fields.iter().find(|spec| spec.field.name == name)
    }

    /// Which kinds the record of the morph-to whose key is in the field `name` may be.
    pub(crate) fn kinds_of(&self, name: &str) -> Option<fn(&str) -> bool> {
        let spec = self.spec_of(name)?;
        Some(spec.kind_field?.parses)
    }

    /// The same form, whose fields `create_only` show only for a new record and `edit_only`
    /// only for a record: a resource's two input structs as one form.
    pub(crate) fn apart(mut self, create_only: Vec<&'static str>, edit_only: Vec<&'static str>) -> Self {
        self.create_only = create_only;
        self.edit_only = edit_only;
        self
    }

    /// The password fields of the form for a record.
    pub(crate) fn password_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| spec.is_password() && !self.create_only.contains(&spec.field.name))
            .map(|spec| spec.field.name)
            .collect()
    }

    /// Where the form opens: for an existing record when `editing`.
    pub(crate) const fn place(&self, editing: bool) -> Place {
        if editing { self.edit_in } else { self.create_in }
    }

    /// How the window both forms open in looks, when the form says.
    pub(crate) const fn window_asked(&self) -> Option<&crate::Window> {
        self.window.as_ref()
    }

    /// Where the form goes once saved, when it says: for an existing record when `editing`.
    pub(crate) const fn after_save(&self, editing: bool) -> Option<AfterSave> {
        if editing { self.after_update } else { self.after_create }
    }

    /// Whether the form for a new record offers "Create & create another".
    pub(crate) const fn creates_another(&self) -> bool {
        self.create_another
    }

    /// What the form says of [`close_on_click_away`](Form::close_on_click_away) and
    /// [`warn_unsaved`](Form::warn_unsaved), if anything.
    pub(crate) fn guards(&self) -> (Option<bool>, Option<bool>) {
        (self.click_away, self.unsaved)
    }

    /// What the form says of [`precognitive`](Form::precognitive), if anything.
    pub(crate) const fn precognitive(&self) -> Option<bool> {
        self.precognitive
    }

    /// Names the field `column` names; it takes a section announced before it.
    #[track_caller]
    fn field<X: FieldOf<M, I, K>, I, K>(self, column: X) -> Self {
        let (name, label) = self.name_of(column);
        let mut form = self.field_named(name);
        if let Some(label) = label {
            form.default_label(label);
        }
        form
    }

    /// The input struct's field `column` names, and the label it gets unless it has one.
    ///
    /// # Panics
    ///
    /// When a resource's form names a relation it doesn't list, or a field of another input
    /// struct than its own: the type can't say either.
    #[track_caller]
    pub(super) fn name_of<X: FieldOf<M, I, K>, I, K>(&self, column: X) -> (&'static str, Option<String>) {
        let relations = self.relations.as_deref().unwrap_or_default();
        column
            .field(relations, &self.inputs)
            .unwrap_or_else(|problem| panic!("Navis: the form of `{}` {problem}", M::META.name))
    }

    /// Names the input struct's field `name`; it takes a section announced before it, and the
    /// blocks waiting for it.
    #[track_caller]
    fn field_named(mut self, name: &str) -> Self {
        let at = self.fields.iter().position(|spec| spec.field.name == name);
        let Some(at) = at else {
            panic!(
                "Navis: the form of `{}` names the field `{name}`, which its input struct doesn't have",
                M::META.name
            );
        };
        if let Some(key) = self.fields[at].drawn_by {
            panic!(
                "Navis: the form of `{}` names the field `{name}`, which `{key}` is drawn with; name the morph-to they hold",
                M::META.name
            );
        }
        name_in_turn(&mut self.fields, at);
        if let Some(section) = self.sections.take() {
            self.fields[at].section = Some(section);
        }
        if let Some(parts) = self.sections.take_parts() {
            self.fields[at].parts = parts;
        }
        self.fields[at].blocks.append(&mut self.blocks);
        self.current = Some(at);
        self
    }

    /// The field being described: the last one named. The cursor keeps every field's option
    /// after a field, so one is always named here.
    pub(super) fn last(&mut self) -> &mut FieldSpec {
        let model = M::META.name;
        let at = self
            .current
            .unwrap_or_else(|| panic!("Navis: the form of `{model}` sets a field option before naming a field"));
        &mut self.fields[at]
    }

    /// The label of the field being described, unless it has one.
    fn default_label(&mut self, label: String) {
        let field = self.last();
        if field.label.is_none() {
            field.label = Some(label);
        }
    }

    /// The fields the user of `request` isn't allowed, and those that wait for one of them.
    pub(crate) fn withheld(&self, request: &Request) -> laravel::Result<WithheldFields> {
        let mut names = Vec::new();
        for spec in &self.fields {
            if !spec.rules.let_in(request)? {
                names.push(spec.field.name);
                names.extend(spec.kind_field.map(|kind| kind.name));
            }
        }
        let ruled = names.len();
        Ok(self.with_waiting(WithheldFields { names, ruled }))
    }

    /// `withheld`, and the fields that wait for one of them: those that show only while it holds
    /// some value, and those that offer what fits it.
    pub(crate) fn with_waiting(&self, mut withheld: WithheldFields) -> WithheldFields {
        while let Some(waiting) = self.fields.iter().find(|spec| {
            let shows = spec.when.as_ref().is_some_and(|(other, _)| withheld.has(other));
            let offers = spec.depends.as_ref().is_some_and(|depends| withheld.has(depends.other));
            (shows || offers) && !withheld.has(spec.field.name)
        }) {
            withheld.names.push(waiting.field.name);
        }
        withheld
    }

    /// The fields with rules of their own, by name.
    pub(crate) fn rules(&self) -> impl Iterator<Item = (&'static str, &Rules)> {
        self.fields
            .iter()
            .filter(|spec| !spec.rules.is_empty())
            .flat_map(|spec| {
                let kind = spec.kind_field.map(|kind| kind.name);
                [Some(spec.field.name), kind]
                    .into_iter()
                    .flatten()
                    .map(|name| (name, &spec.rules))
            })
    }

    /// The fields that pick a related record.
    pub(crate) fn has_field(&self, name: &str) -> bool {
        self.fields.iter().any(|spec| spec.field.name == name)
    }

    pub(crate) fn picker_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .map(|spec| spec.field.name)
            .filter(|name| self.picker(name, PickerDefaults::default(), None).is_some())
            .collect()
    }

    /// The picker of the field `name`: the key of a belongs-to the resource lists, or the keys of
    /// a many-to-many in `sync(..)`. `defaults` are the panel's, for what neither the field nor
    /// the form says. One that waits for another field offers the records for that field's value,
    /// `given`, and none without it.
    pub(crate) fn picker(&self, name: &str, defaults: PickerDefaults, given: Option<&str>) -> Option<Picker> {
        let spec = self.spec_of(name)?;
        if spec.kind_field.is_some() {
            return Some(Picker {
                related: PickedFrom::Kind(given.map(str::to_owned)),
                narrowing: None,
                owner: None,
                title: None,
                creatable: false,
                editable: false,
                many: false,
            });
        }
        let narrowing = match &spec.depends {
            Some(depends) => depends.narrowing(spec.options.clone(), given),
            None => spec.options.clone(),
        };
        self.relations
            .iter()
            .flatten()
            .find_map(|relation| match (&relation.kind, relation.related) {
                (RelationKind::BelongsTo { foreign_key, owner }, Related::Model { model, .. })
                    if *foreign_key == name =>
                {
                    Some(Picker {
                        related: PickedFrom::Model(model),
                        narrowing: narrowing.clone(),
                        owner: *owner,
                        title: spec.record_title.clone(),
                        creatable: spec.creatable.or(self.creatable).unwrap_or(defaults.creatable),
                        editable: spec.editable.or(self.editable).unwrap_or(defaults.editable),
                        many: false,
                    })
                }
                (RelationKind::ManyToMany { synced: true, .. }, Related::Model { model, .. })
                    if relation.name == name =>
                {
                    Some(Picker {
                        related: PickedFrom::Model(model),
                        narrowing: narrowing.clone(),
                        owner: None,
                        title: spec.record_title.clone(),
                        creatable: false,
                        editable: false,
                        many: true,
                    })
                }
                _ => None,
            })
    }

    /// The picker of the field `name` whatever the field it waits for holds: every record it may
    /// offer.
    pub(crate) fn picker_of_all(&self, name: &str) -> Option<Picker> {
        let spec = self.spec_of(name)?;
        Some(Picker {
            narrowing: spec.options.clone(),
            ..self.picker(name, PickerDefaults::default(), None)?
        })
    }

    /// What the list `name` is read from when the form sends nothing for it: none for one the
    /// input struct does without.
    pub(crate) fn empty_of(&self, name: &str) -> Option<serde_json::Value> {
        empty_list(&self.spec_of(name)?.field)
    }

    /// The fields that hold the links of a many-to-many in `sync(..)`, written once the record is
    /// saved, not as its own lists.
    pub(crate) fn link_fields(&self) -> Vec<&'static str> {
        self.relations
            .iter()
            .flatten()
            .filter(|relation| matches!(relation.kind, RelationKind::ManyToMany { synced: true, .. }))
            .map(|relation| relation.name)
            .collect()
    }

    /// Whether the form for a record, when `editing`, or for a new record, shows the field to
    /// whoever is allowed it.
    pub(super) fn shows(&self, spec: &FieldSpec, editing: bool) -> bool {
        let name = spec.field.name;
        match spec.per_form {
            Some(PerForm::Disabled) => true,
            Some(PerForm::DisabledOnEdit) => editing || !self.edit_only.contains(&name),
            Some(PerForm::OnlyOnCreate) => !editing,
            Some(PerForm::OnlyOnEdit) => editing,
            None if editing => !self.create_only.contains(&name),
            None => !self.edit_only.contains(&name),
        }
    }

    /// The fields the form for a record, when `editing`, or for a new record, doesn't show,
    /// `withheld` included.
    pub(super) fn hidden_in(&self, editing: bool, withheld: &WithheldFields) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| !self.shows(spec, editing) || withheld.has(spec.field.name))
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The fields the form for a record, when `editing`, or for a new record, shows disabled.
    pub(super) fn disabled_in(&self, editing: bool) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| spec.per_form.is_some_and(|per_form| !per_form.sends(editing)) && self.shows(spec, editing))
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The fields the form for a record, when `editing`, or for a new record, doesn't send:
    /// those it doesn't show, `withheld` included, and those it shows disabled. A value sent for
    /// one anyway is dropped before the input struct reads it.
    pub(crate) fn unsent(&self, editing: bool, withheld: &WithheldFields) -> Vec<&'static str> {
        let mut unsent = self.hidden_in(editing, withheld);
        unsent.extend(self.disabled_in(editing));
        unsent
    }

    /// The fields whose place in the two forms the resource's form says, with what it says.
    pub(crate) fn per_form(&self) -> impl Iterator<Item = (&'static str, PerForm)> + '_ {
        self.fields
            .iter()
            .filter_map(|spec| Some((spec.field.name, spec.per_form?)))
    }

    /// Whether, of the resource's two input structs, only that of the form for a record has the
    /// field, when `editing`, or only that of the form for a new record.
    pub(crate) fn only_in(&self, name: &str, editing: bool) -> bool {
        if editing {
            self.edit_only.contains(&name)
        } else {
            self.create_only.contains(&name)
        }
    }
}

/// `fields` with the two of each morph-to of `relations` as one: the field of its key draws the one
/// of what its record is, and offers the records of the kind that one holds. One without the other
/// stops the application where the relations are checked.
fn with_morphs(mut fields: Vec<FieldSpec>, relations: &[RelationSpec]) -> Vec<FieldSpec> {
    for relation in relations {
        let (RelationKind::MorphTo { type_column, id_column }, Related::Morph { parses }) =
            (&relation.kind, relation.related)
        else {
            continue;
        };
        let place = |name: &str| fields.iter().position(|spec| spec.field.name == name);
        let (Some(kind), Some(key)) = (place(type_column), place(id_column)) else {
            continue;
        };
        fields[kind].drawn_by = Some(id_column);
        fields[key].kind_field = Some(MorphField {
            name: type_column,
            parses,
        });
        fields[key].depends = Some(Depends {
            other: type_column,
            offers: Offers::Kinds(parses),
        });
    }
    fields
}

impl<M: Model, C: Cursor, I> Form<M, C, I> {
    /// Where the form for a new record opens. A page by default.
    #[must_use]
    pub fn create_in(self, place: Place) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| form.create_in = place)
    }

    /// Where the form for an existing record opens. A page by default.
    #[must_use]
    pub fn edit_in(self, place: Place) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| form.edit_in = place)
    }

    /// Where both forms open.
    #[must_use]
    pub fn open_in(self, place: Place) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| (form.create_in, form.edit_in) = (place, place))
    }

    /// How the dialog or drawer both forms open in looks: its width, its heading in place of
    /// "Edit ..." and "New ...", what it says under it. A form on a page of its own shows them
    /// too, at the page's own width.
    ///
    /// ```ignore
    /// form.open_in(Place::Drawer).window(Window::new().width(Width::Wide).icon(Icon::Package))
    /// ```
    ///
    /// `:title` in its texts is the record's title; the form for a new record, which has none yet,
    /// leaves such a text out and keeps its own heading. An action's form takes its window from the action:
    /// [`Action::window`](crate::Action::window).
    ///
    /// # Panics
    ///
    /// At start, when a text names a placeholder other than `:title`, `:label` and `:plural`.
    #[must_use]
    pub fn window(self, window: crate::Window) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| form.window = Some(window))
    }

    /// Where the form for a new record goes once the record is created: back where it was
    /// opened from by default, or as the panel's
    /// [`after_create`](crate::Panel::after_create) says.
    ///
    /// ```ignore
    /// form.after_create(AfterSave::View).after_update(AfterSave::Back)
    /// ```
    #[must_use]
    pub fn after_create(self, after: AfterSave) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| form.after_create = Some(after))
    }

    /// Where the form for a record goes once it is saved: back where it was opened from by
    /// default, or as the panel's [`after_update`](crate::Panel::after_update) says.
    #[must_use]
    pub fn after_update(self, after: AfterSave) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| form.after_update = Some(after))
    }

    /// Takes "Create & create another" away from the form for a new record.
    #[must_use]
    pub fn without_create_another(self) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| form.create_another = false)
    }

    /// Whether the form's pickers create related records ([`creatable`](Self::creatable)),
    /// unless a field says; the panel's
    /// [`creatable_pickers`](crate::Panel::creatable_pickers) otherwise.
    #[must_use]
    pub fn creatable_pickers(self, on: bool) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| form.creatable = Some(on))
    }

    /// Whether the form's pickers change the picked record ([`editable`](Self::editable)),
    /// unless a field says; the panel's [`editable_pickers`](crate::Panel::editable_pickers)
    /// otherwise.
    #[must_use]
    pub fn editable_pickers(self, on: bool) -> Form<M, C::Settled, I>
    where
        I: ResourceForm,
    {
        self.setting(|form| form.editable = Some(on))
    }

    /// Whether a click on the dimmed page beside the form's dialog or drawer closes it, as
    /// Escape does: on by default, or as the panel's
    /// [`close_on_click_away`](crate::Panel::close_on_click_away) says. A form with changes asks
    /// before it closes, when it [warns](Self::warn_unsaved).
    #[must_use]
    pub fn close_on_click_away(self, on: bool) -> Form<M, C::Settled, I> {
        self.setting(|form| form.click_away = Some(on))
    }

    /// Whether leaving the form with changes not saved asks first: closing its dialog, following
    /// a link, going back, reloading or closing the tab. On by default, or as the panel's
    /// [`warn_unsaved`](crate::Panel::warn_unsaved) says.
    #[must_use]
    pub fn warn_unsaved(self, on: bool) -> Form<M, C::Settled, I> {
        self.setting(|form| form.unsaved = Some(on))
    }

    /// Whether the form's fields are checked as they are filled in, by the framework's
    /// Precognition: what is wrong with a field shows once the user leaves it changed, and goes
    /// once it is put right. Nothing is saved by it. Off by default, or as the panel's
    /// [`precognitive`](crate::Panel::precognitive) says: each check is a request that runs the
    /// rules of the fields it asks about, those that ask the database among them.
    ///
    /// ```ignore
    /// form.precognitive(true).field(Order::number).field(Order::customer)
    /// ```
    #[must_use]
    pub fn precognitive(self, on: bool) -> Form<M, C::Settled, I> {
        self.setting(|form| form.precognitive = Some(on))
    }
}

impl<M: Model, C, I> Form<M, C, I> {
    conditional!();

    /// Names the field that fills this column, `.field(Post::title)`; the foreign key of a
    /// belongs-to the resource lists in `relations(..)`, `.field(Post::author)`; the links of a
    /// many-to-many in `sync(..)`, `.field(Post::tags)`; the records of a has-many in `rows(..)`,
    /// `.field(Order::lines)`; or a field of the input struct,
    /// `.field(StorePost::cover)`, which `#[derive(navis::Fields)]` names. An action's form names
    /// a field of the action's input struct only, `.field(Restock::note)`. The methods that
    /// follow change this field; those about a kind of value take only a field of that kind.
    ///
    /// # Panics
    ///
    /// When the input struct has no field of the column's name. On a resource's form, also when
    /// the relation isn't listed or isn't a belongs-to, a
    /// many-to-many in `sync(..)` or a has-many in `rows(..)`, or the field is of another struct than the input the form
    /// saves through (a resource may save through two, so its type can't say which).
    #[must_use]
    #[track_caller]
    pub fn field<X: FieldOf<M, I, K>, K>(self, column: X) -> Form<M, X::Cursor, I> {
        Form::at(self.spec.field(column))
    }

    /// Which of the related records the field offers, from the related resource's own, which
    /// its scope already narrows:
    ///
    /// ```ignore
    /// form.field(Post::author).options(|users| users.filter(User::is_admin.eq(true)))
    /// ```
    #[must_use]
    pub fn options(
        mut self,
        narrow: impl Fn(Builder<C::Related>) -> Builder<C::Related> + Send + Sync + 'static,
    ) -> Self
    where
        C: PickerCursor,
        C::Related: Model,
    {
        self.spec.last().options = Some(Narrowing::new::<C::Related>(Arc::new(narrow)));
        self
    }

    /// What the field calls each related record it offers, in its list, its search results, the
    /// page it is chosen on without the script, and where it is only shown; the related
    /// resource's title otherwise:
    ///
    /// ```ignore
    /// form.field(Order::customer).record_title(|customer| format!("{} — {}", customer.name, customer.city))
    /// ```
    #[must_use]
    pub fn record_title(mut self, title: impl Fn(&C::Related) -> String + Send + Sync + 'static) -> Self
    where
        C: PickerCursor,
        C::Related: Model,
    {
        let title: TitleOf<C::Related> = Arc::new(title);
        self.spec.last().record_title = Some(Titling(Arc::new(title)));
        self
    }

    /// Whether the belongs-to's field offers a button that creates a related record, in the
    /// related resource's own form (a dialog over this one, a page of its own without the
    /// script), and picks it, keeping what this form holds. It shows only to users who may
    /// create such a record. The field's word wins over the form's
    /// ([`creatable_pickers`](Self::creatable_pickers)), which wins over the panel's.
    ///
    /// ```ignore
    /// form.field(Order::customer).creatable(true)
    /// ```
    #[must_use]
    pub fn creatable(mut self, on: bool) -> Self
    where
        C: BelongsToCursor,
    {
        self.spec.last().creatable = Some(on);
        self
    }

    /// Whether the belongs-to's field offers a button that changes the picked record in the
    /// related resource's own form (a dialog over this one, a page of its own without the
    /// script); once saved, the picker shows the record's new title, and this form keeps what
    /// it holds. It shows while the record picked is one the user may change. The field's word
    /// wins over the form's ([`editable_pickers`](Self::editable_pickers)), which wins over the
    /// panel's.
    ///
    /// ```ignore
    /// form.field(Order::customer).editable(true)
    /// ```
    #[must_use]
    pub fn editable(mut self, on: bool) -> Self
    where
        C: BelongsToCursor,
    {
        self.spec.last().editable = Some(on);
        self
    }

    /// The field's label. Without it the label is the field's name in words.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self
    where
        C: FieldCursor,
    {
        self.spec.last().label = Some(label.into());
        self
    }

    /// A line of help under the field: text, or the id of a message in the application's
    /// translations, as are a section's heading and description and a field's placeholder.
    #[must_use]
    pub fn helper(mut self, text: impl Into<String>) -> Self
    where
        C: FieldCursor,
    {
        self.spec.last().helper = Some(text.into());
        self
    }

    /// What the empty field shows.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self
    where
        C: FieldCursor,
    {
        self.spec.last().placeholder = Some(text.into());
        self
    }

    /// Who gets the field, from the page's context, as everywhere in the panel. Anyone else's form
    /// doesn't have it, nor a field that [shows only while](Self::visible_when) it holds some value,
    /// nor does a record's page laid out as the form; a value they send for it anyway is dropped. It
    /// is asked once a request; given again, both must agree.
    ///
    /// ```ignore
    /// form.field(Order::discount).allowed(|cx: &PageContext<User>| cx.user().is_manager)
    /// ```
    ///
    /// In the form for a new record the input struct must let the field be missing, as an `Option`
    /// or a `Sometimes`. When a record is saved its own value stays, so the struct's field may be
    /// one a record needs: the panel gives the struct the value the record has, whose rules are
    /// checked as any value's.
    ///
    /// The field's rule is about the form. The table's column of the same name takes
    /// [its own](crate::Table::allowed).
    ///
    /// # Panics
    ///
    /// At start, when `U` isn't the panel's type of user, when the form for a new record can't do
    /// without the field, and when the form for a record can't and the record has no value to keep
    /// for it.
    #[must_use]
    pub fn allowed<U: PanelUser>(mut self, allowed: impl Fn(&PageContext<U>) -> bool + Send + Sync + 'static) -> Self
    where
        C: FieldCursor,
        I: ResourceForm,
    {
        self.spec.last().rules.add(allowed);
        self
    }

    /// Shows the field in both forms but never sends it: the form for a record shows the
    /// record's value, the form for a new record what it starts with. For a value only the
    /// application writes, such as an order's number. A value sent for it anyway is dropped
    /// before the input struct reads it, so it is never saved; the input struct must let it be
    /// left out, as an `Option` or a `Sometimes`, which is checked at start.
    ///
    /// ```ignore
    /// form.field(Order::number).disabled()
    /// ```
    #[must_use]
    pub fn disabled(mut self) -> Self
    where
        C: FieldCursor,
        I: ResourceForm,
    {
        self.spec.last().per_form = Some(PerForm::Disabled);
        self
    }

    /// Set in the form for a new record, then shown but not sent in the form for a record:
    /// a slug, a SKU, an email that never changes. A value sent for it from the form for a
    /// record is dropped before the input struct reads it, so the update's input struct must let
    /// it be left out: a `Sometimes`, which keeps the record's value (an `Option` would write
    /// `None`), or no field of that name at all. That is checked at start.
    ///
    /// ```ignore
    /// form.field(Post::slug).disabled_on_edit()
    /// ```
    ///
    /// With two input structs, a field only the store's has is left out of the form for a
    /// record; this shows it there, disabled.
    #[must_use]
    pub fn disabled_on_edit(mut self) -> Self
    where
        C: FieldCursor,
        I: ResourceForm,
    {
        self.spec.last().per_form = Some(PerForm::DisabledOnEdit);
        self
    }

    /// Only in the form for a new record, such as a first password. The form for a record
    /// neither shows nor sends it, and a value sent for it there anyway is dropped, so the
    /// update's input struct must let it be left out (`Option` or `Sometimes`), as is checked
    /// at start. With two input structs a field only the store's has is there already.
    #[must_use]
    pub fn only_on_create(mut self) -> Self
    where
        C: FieldCursor,
        I: ResourceForm,
    {
        self.spec.last().per_form = Some(PerForm::OnlyOnCreate);
        self
    }

    /// Only in the form for a record, such as notes about it. The form for a new record
    /// neither shows nor sends it, and a value sent for it there anyway is dropped, so the
    /// store's input struct must let it be left out (`Option` or `Sometimes`), as is checked at
    /// start.
    #[must_use]
    pub fn only_on_edit(mut self) -> Self
    where
        C: FieldCursor,
        I: ResourceForm,
    {
        self.spec.last().per_form = Some(PerForm::OnlyOnEdit);
        self
    }
}
