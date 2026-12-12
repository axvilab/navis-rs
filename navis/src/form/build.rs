//! Building a form: where it opens, its fields, pickers and labels, and which form shows a field.

use super::*;

impl<M: Model> Form<M> {
    /// The form generated from the input struct's fields. The key of a listed belongs-to is
    /// labelled by its relation: `author_id` reads "Author".
    pub(crate) fn generated(fields: Vec<Field>, relations: Option<Vec<RelationSpec>>) -> Self {
        let relation_label = |name: &str| {
            relations.iter().flatten().find_map(|relation| match relation.kind {
                RelationKind::BelongsTo { foreign_key, .. } if foreign_key == name => Some(words(relation.name)),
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
        Self {
            fields,
            blocks: Vec::new(),
            current: None,
            pending_section: None,
            columns: None,
            creatable: None,
            editable: None,
            click_away: None,
            unsaved: None,
            create_in: Place::Page,
            edit_in: Place::Page,
            after_create: None,
            after_update: None,
            create_another: true,
            affixes: Vec::new(),
            relations,
            create_only: Vec::new(),
            edit_only: Vec::new(),
            model: PhantomData,
        }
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
            .filter(|spec| control(&spec.field) == Some("password") && !self.create_only.contains(&spec.field.name))
            .map(|spec| spec.field.name)
            .collect()
    }

    /// Where the form for a new record opens. A page by default.
    #[must_use]
    pub fn create_in(mut self, place: Place) -> Self {
        self.create_in = place;
        self
    }

    /// Where the form for an existing record opens. A page by default.
    #[must_use]
    pub fn edit_in(mut self, place: Place) -> Self {
        self.edit_in = place;
        self
    }

    /// Where both forms open.
    #[must_use]
    pub fn open_in(self, place: Place) -> Self {
        self.create_in(place).edit_in(place)
    }

    /// Where the form opens: for an existing record when `editing`.
    pub(crate) const fn place(&self, editing: bool) -> Place {
        if editing { self.edit_in } else { self.create_in }
    }

    /// Where the form for a new record goes once the record is created: back where it was
    /// opened from by default, or as the panel's
    /// [`after_create`](crate::Panel::after_create) says.
    ///
    /// ```ignore
    /// form.after_create(AfterSave::View).after_update(AfterSave::Back)
    /// ```
    #[must_use]
    pub const fn after_create(mut self, after: AfterSave) -> Self {
        self.after_create = Some(after);
        self
    }

    /// Where the form for a record goes once it is saved: back where it was opened from by
    /// default, or as the panel's [`after_update`](crate::Panel::after_update) says.
    #[must_use]
    pub const fn after_update(mut self, after: AfterSave) -> Self {
        self.after_update = Some(after);
        self
    }

    /// Takes "Create & create another" away from the form for a new record.
    #[must_use]
    pub const fn without_create_another(mut self) -> Self {
        self.create_another = false;
        self
    }

    /// Where the form goes once saved, when it says: for an existing record when `editing`.
    pub(crate) const fn after_save(&self, editing: bool) -> Option<AfterSave> {
        if editing { self.after_update } else { self.after_create }
    }

    /// Whether the form for a new record offers "Create & create another".
    pub(crate) const fn creates_another(&self) -> bool {
        self.create_another
    }

    /// Names the field that fills this column, `.field(Post::title)`, or the foreign key of a
    /// belongs-to the resource lists in `relations(..)`, `.field(Post::author)`. The methods that
    /// follow change this field.
    ///
    /// # Panics
    ///
    /// When the input struct has no field of that name, or the relation isn't listed or isn't a
    /// belongs-to.
    #[must_use]
    #[track_caller]
    pub fn field<C: FieldOf<M, K>, K>(self, column: C) -> Self {
        let (name, label) = match column.field(self.relations.as_deref()) {
            Ok(found) => found,
            Err(problem) if self.relations.is_none() => {
                panic!("Navis: an action's form on `{}` {problem}", M::META.name)
            }
            Err(problem) => panic!("Navis: the form of `{}` {problem}", M::META.name),
        };
        let form = self.field_named(name);
        match label {
            Some(label) => form.default_label(label),
            None => form,
        }
    }

    /// Which of the related records the belongs-to's field offers, from the related resource's
    /// own, which its scope already narrows:
    ///
    /// ```ignore
    /// form.field(Post::author).options(|users: Builder<User>| users.filter(User::is_admin.eq(true)))
    /// ```
    ///
    /// # Panics
    ///
    /// When the field isn't the key of a belongs-to the resource lists, or `N` isn't the model the
    /// relation leads to.
    #[must_use]
    #[track_caller]
    pub fn options<N: Model>(mut self, narrow: impl Fn(Builder<N>) -> Builder<N> + Send + Sync + 'static) -> Self {
        self.check_related::<N>("options");
        let narrow: Narrow<N> = Arc::new(narrow);
        self.last().options = Some(Narrowing(Arc::new(narrow)));
        self
    }

    /// What the field calls each related record it offers, in its list, its search results, the
    /// page it is chosen on without the script, and where it is only shown; the related
    /// resource's title otherwise:
    ///
    /// ```ignore
    /// form.field(Order::customer).record_title(|customer: &Customer| format!("{} — {}", customer.name, customer.city))
    /// ```
    ///
    /// # Panics
    ///
    /// When the field isn't the key of a belongs-to the resource lists, or `N` isn't the model the
    /// relation leads to.
    #[must_use]
    #[track_caller]
    pub fn record_title<N: Model>(mut self, title: impl Fn(&N) -> String + Send + Sync + 'static) -> Self {
        self.check_related::<N>("record titles");
        let title: TitleOf<N> = Arc::new(title);
        self.last().record_title = Some(Titling(Arc::new(title)));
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
    ///
    /// # Panics
    ///
    /// When the field isn't the key of a belongs-to the resource lists.
    #[must_use]
    #[track_caller]
    pub fn creatable(mut self, on: bool) -> Self {
        self.check_picker("creatable");
        self.last().creatable = Some(on);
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
    ///
    /// # Panics
    ///
    /// When the field isn't the key of a belongs-to the resource lists.
    #[must_use]
    #[track_caller]
    pub fn editable(mut self, on: bool) -> Self {
        self.check_picker("editable");
        self.last().editable = Some(on);
        self
    }

    /// Whether the form's pickers create related records ([`creatable`](Self::creatable)),
    /// unless a field says; the panel's
    /// [`creatable_pickers`](crate::Panel::creatable_pickers) otherwise.
    #[must_use]
    pub fn creatable_pickers(mut self, on: bool) -> Self {
        self.creatable = Some(on);
        self
    }

    /// Whether a click on the dimmed page beside the form's dialog or drawer closes it, as
    /// Escape does: on by default, or as the panel's
    /// [`close_on_click_away`](crate::Panel::close_on_click_away) says. A form with changes asks
    /// before it closes, when it [warns](Self::warn_unsaved).
    #[must_use]
    pub fn close_on_click_away(mut self, on: bool) -> Self {
        self.click_away = Some(on);
        self
    }

    /// Whether leaving the form with changes not saved asks first: closing its dialog, following
    /// a link, going back, reloading or closing the tab. On by default, or as the panel's
    /// [`warn_unsaved`](crate::Panel::warn_unsaved) says.
    #[must_use]
    pub fn warn_unsaved(mut self, on: bool) -> Self {
        self.unsaved = Some(on);
        self
    }

    /// What the form says of [`close_on_click_away`](Self::close_on_click_away) and
    /// [`warn_unsaved`](Self::warn_unsaved), if anything.
    pub(crate) fn guards(&self) -> (Option<bool>, Option<bool>) {
        (self.click_away, self.unsaved)
    }

    /// Whether the form's pickers change the picked record ([`editable`](Self::editable)),
    /// unless a field says; the panel's [`editable_pickers`](crate::Panel::editable_pickers)
    /// otherwise.
    #[must_use]
    pub fn editable_pickers(mut self, on: bool) -> Self {
        self.editable = Some(on);
        self
    }

    /// Stops at start unless the field being described is the key of a listed belongs-to, which
    /// `what` the form makes it.
    #[track_caller]
    fn check_picker(&mut self, what: &str) {
        let field = self.last().field.name;
        let picks = self.relations.iter().flatten().any(
            |relation| matches!(&relation.kind, RelationKind::BelongsTo { foreign_key, .. } if *foreign_key == field),
        );
        assert!(
            picks,
            "Navis: the form of `{}` makes `{field}` {what}, which only the key of a belongs-to in `relations(..)` is",
            M::META.name
        );
    }

    /// Stops at start unless the field being described is the key of a listed belongs-to to `N`,
    /// which `what` is given for.
    #[track_caller]
    fn check_related<N: Model>(&mut self, what: &str) {
        let model_name = M::META.name;
        let field = self.last().field.name;
        let related = self
            .relations
            .iter()
            .flatten()
            .find_map(|relation| match (&relation.kind, relation.related) {
                (RelationKind::BelongsTo { foreign_key, .. }, Related::Model { model, name })
                    if *foreign_key == field =>
                {
                    Some((model, name))
                }
                (RelationKind::ManyToMany { synced: true, .. }, Related::Model { model, name })
                    if relation.name == field =>
                {
                    Some((model, name))
                }
                _ => None,
            });
        let Some((model, name)) = related else {
            panic!(
                "Navis: the form of `{model_name}` gives `{field}` {what}, which only the key of a belongs-to in `relations(..)` or a many-to-many in `sync(..)` takes"
            );
        };
        assert!(
            model == std::any::TypeId::of::<N>(),
            "Navis: the form of `{model_name}` gives `{field}` {what} of `{}`; its relation leads to `{name}`",
            N::META.name
        );
    }

    /// The fields that pick a related record.
    pub(crate) fn picker_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .map(|spec| spec.field.name)
            .filter(|name| self.picker(name, PickerDefaults::default()).is_some())
            .collect()
    }

    /// The picker of the field `name`: the key of a belongs-to the resource lists, or the keys of
    /// a many-to-many in `sync(..)`. `defaults` are the panel's, for what neither the field nor
    /// the form says.
    pub(crate) fn picker(&self, name: &str, defaults: PickerDefaults) -> Option<Picker> {
        let spec = self.fields.iter().find(|spec| spec.field.name == name)?;
        self.relations
            .iter()
            .flatten()
            .find_map(|relation| match (&relation.kind, relation.related) {
                (RelationKind::BelongsTo { foreign_key, owner }, Related::Model { model, .. })
                    if *foreign_key == name =>
                {
                    Some(Picker {
                        related: model,
                        narrowing: spec.options.clone(),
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
                        related: model,
                        narrowing: spec.options.clone(),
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

    /// The label of the field being described, unless it has one.
    fn default_label(mut self, label: String) -> Self {
        let field = self.last();
        if field.label.is_none() {
            field.label = Some(label);
        }
        self
    }

    /// Names a field of the input struct that isn't a column of the model.
    ///
    /// # Panics
    ///
    /// When the input struct has no field of that name.
    #[must_use]
    #[track_caller]
    pub fn field_named(mut self, name: &str) -> Self {
        let at = self.fields.iter().position(|spec| spec.field.name == name);
        let Some(at) = at else {
            panic!(
                "Navis: the form of `{}` names the field `{name}`, which its input struct doesn't have",
                M::META.name
            );
        };
        if let Some(section) = self.pending_section.take() {
            self.fields[at].section = Some(section);
        }
        self.fields[at].blocks.append(&mut self.blocks);
        self.current = Some(at);
        self
    }

    pub(super) fn last(&mut self) -> &mut FieldSpec {
        let model = M::META.name;
        let at = self
            .current
            .unwrap_or_else(|| panic!("Navis: the form of `{model}` sets a field option before naming a field"));
        &mut self.fields[at]
    }

    /// The field's label. Without it the label is the field's name in words.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.last().label = Some(label.into());
        self
    }

    /// A line of help under the field: text, or the id of a message in the application's
    /// translations, as are a section's heading and description and a field's placeholder.
    #[must_use]
    pub fn helper(mut self, text: impl Into<String>) -> Self {
        self.last().helper = Some(text.into());
        self
    }

    /// What the empty field shows.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.last().placeholder = Some(text.into());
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
    ///
    /// # Panics
    ///
    /// On an action's form, which has one form only.
    #[must_use]
    #[track_caller]
    pub fn disabled(self) -> Self {
        self.on_forms(PerForm::Disabled)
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
    ///
    /// # Panics
    ///
    /// On an action's form, which has one form only.
    #[must_use]
    #[track_caller]
    pub fn disabled_on_edit(self) -> Self {
        self.on_forms(PerForm::DisabledOnEdit)
    }

    /// Only in the form for a new record, such as a first password. The form for a record
    /// neither shows nor sends it, and a value sent for it there anyway is dropped, so the
    /// update's input struct must let it be left out (`Option` or `Sometimes`), as is checked
    /// at start. With two input structs a field only the store's has is there already.
    ///
    /// # Panics
    ///
    /// On an action's form, which has one form only.
    #[must_use]
    #[track_caller]
    pub fn only_on_create(self) -> Self {
        self.on_forms(PerForm::OnlyOnCreate)
    }

    /// Only in the form for a record, such as notes about it. The form for a new record
    /// neither shows nor sends it, and a value sent for it there anyway is dropped, so the
    /// store's input struct must let it be left out (`Option` or `Sometimes`), as is checked at
    /// start.
    ///
    /// # Panics
    ///
    /// On an action's form, which has one form only.
    #[must_use]
    #[track_caller]
    pub fn only_on_edit(self) -> Self {
        self.on_forms(PerForm::OnlyOnEdit)
    }

    #[track_caller]
    fn on_forms(mut self, per_form: PerForm) -> Self {
        if self.relations.is_none() {
            let field = self.last().field.name;
            panic!(
                "Navis: an action's form on `{}` makes `{field}` {}, but it has one form only; a field it shouldn't send belongs out of the action's input struct",
                M::META.name,
                per_form.method()
            );
        }
        self.last().per_form = Some(per_form);
        self
    }

    /// Whether the form for a record, when `editing`, or for a new record, shows the field.
    fn shows(&self, spec: &FieldSpec, editing: bool) -> bool {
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

    /// The fields the form for a record, when `editing`, or for a new record, doesn't show.
    pub(super) fn hidden_in(&self, editing: bool) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| !self.shows(spec, editing))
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
    /// those it doesn't show and those it shows disabled. A value sent for one anyway is
    /// dropped before the input struct reads it.
    pub(crate) fn unsent(&self, editing: bool) -> Vec<&'static str> {
        let mut unsent = self.hidden_in(editing);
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
