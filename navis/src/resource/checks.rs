//! What a resource is checked against as the panel starts, its built-in delete, and the files a
//! delete leaves.

use std::panic::{self, AssertUnwindSafe};

use super::*;

/// The resource's `fn table`, which runs once, at start. The framework's helpers for the time, the
/// user and the request panic there with no word of the table, so this says what to write instead.
pub(super) fn described_table<R: Resource>(table: Table<R::Model>) -> Table<R::Model, impl crate::table::Complete> {
    let described = panic::catch_unwind(AssertUnwindSafe(|| R::table(table)));
    described.unwrap_or_else(|cause| {
        let said = cause.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(
            !said.contains("can only be used inside the application"),
            "Navis: `fn table` of `{}` runs once, at start, before there is a time, a user or a request. A tab \
             whose condition needs one takes it in `.tab_using(..)`, which runs on each visit, and so does `fn \
             query`.",
            short_name(std::any::type_name::<R>())
        );
        panic::resume_unwind(cause)
    })
}

/// Whether `spec` is the built-in delete.
pub(super) fn is_delete<M: Model>(spec: &Spec<M>) -> bool {
    spec.slug() == "delete" && matches!(spec.gate, Gate::Permission(Permission::Delete))
}

/// Whether `spec` is allowed as deleting is, by the policy's `delete`: the built-in delete, and
/// an action with `.permission(Permission::Delete)`. A related list without delete leaves them
/// all out.
pub(super) fn deletes<M: Model>(spec: &Spec<M>) -> bool {
    matches!(spec.gate, Gate::Permission(Permission::Delete))
}

/// The resource's actions, checked, with the built-in delete last: two of a kind can't share an
/// address. Which kind runs how, and that only a row action is offered on the record, is in
/// their types.
pub(super) fn checked_actions<R: Queries + Access + Writes>(
    mut actions: Actions<R::Model>,
    shelves: &[Shelf],
) -> Actions<R::Model> {
    let resource = short_name(std::any::type_name::<R>());
    assert!(
        actions.bulk_limit > 0,
        "Navis: `{resource}`'s `bulk_limit` is 0, so no bulk action could run; give it at least 1"
    );
    if actions.delete {
        actions.row.push(delete::<R>(shelves.to_vec(), "Delete :title?"));
        actions.bulk.push(delete_many::<R>(shelves.to_vec()));
    }
    for (kind, specs) in [("row", &actions.row), ("bulk", &actions.bulk)] {
        let mut slugs = std::collections::HashSet::new();
        for spec in specs {
            assert!(
                slugs.insert(spec.slug()),
                "Navis: two {kind} actions of `{resource}` have the address `{}`; give one another name",
                spec.slug()
            );
            // What only a resource's form has doesn't compile on an action's (`ResourceForm`); a
            // file field is in the input struct's type, which the form can't read at compile time.
            if let Some(form) = &spec.form {
                assert!(
                    form.files().next().is_none(),
                    "Navis: the action `{}` of `{resource}` asks for a file, which an action's form can't take yet",
                    spec.label
                );
            }
        }
    }
    actions
}

/// Stops at start when a form of the resource doesn't send a field that the form's input struct
/// can't do without: it is neither an `Option` nor a `Sometimes`, so every save from that form
/// would fail. Also when a field is said to be in the one form that hasn't it.
pub(super) fn check_unsent<R: Queries + Access + Writes>(form: &FormSpec<R::Model>, creates: bool, edits: bool) {
    let resource = short_name(std::any::type_name::<R>());
    let (store_input, update_input) = R::inputs();
    let forms = [
        (false, creates, R::fields(), store_input, "the form for a new record"),
        (true, edits, R::update_fields(), update_input, "the edit form"),
    ];
    for (name, per_form) in form.per_form() {
        // A field said to be only in one form, whose input struct hasn't it, is in no form.
        let other = match per_form {
            form::PerForm::OnlyOnCreate => Some(true),
            form::PerForm::OnlyOnEdit => Some(false),
            _ => None,
        };
        if let Some(editing) = other {
            assert!(
                !form.only_in(name, editing),
                "Navis: the form of `{resource}` says `{name}` is {}, but only the other form's input struct has it, so no form would show it",
                per_form.method()
            );
        }
        for (editing, offered, fields, input, which) in &forms {
            if !*offered || per_form.sends(*editing) {
                continue;
            }
            let required = fields
                .iter()
                .flatten()
                .find(|field| field.name == name)
                .filter(|field| !field.may_be_left_out());
            if required.is_some() {
                let input = input.map_or("the input struct", short_name);
                panic!(
                    "Navis: the field `{name}` isn't sent by {which} ({}), so `{input}::{name}` must be an `Option`/`Sometimes`",
                    per_form.method()
                );
            }
        }
    }
}

/// Stops at start when a form of the resource can't be saved without a field that `.allowed(..)`
/// keeps from some users: see [`FormSpec::check_withheld`].
pub(super) fn check_withheld<R: Queries + Access + Writes>(form: &FormSpec<R::Model>, creates: bool, edits: bool) {
    let resource = short_name(std::any::type_name::<R>());
    let (store_input, update_input) = R::inputs();
    for (editing, offered, fields, input) in [
        (false, creates, R::fields(), store_input),
        (true, edits, R::update_fields(), update_input),
    ] {
        if let (true, Some(fields)) = (offered, fields) {
            let input = input.map_or("the input struct", short_name);
            form.check_withheld(editing, (resource, input), &fields);
        }
    }
}

/// Stops at start when a column's `.editable()` can't work: no cell of it could be saved as the
/// form for a record would be, with that one change.
pub(super) fn check_cells<R: Queries + Access + Writes>(
    table: &TableSpec<R::Model>,
    form: Option<&FormSpec<R::Model>>,
    edits: bool,
) {
    let resource = short_name(std::any::type_name::<R>());
    let mut editable = table.columns().iter().filter(|column| column.editable).peekable();
    let Some(first) = editable.peek().map(|column| column.name.clone()) else {
        return;
    };
    let refuse = |name: &str, why: &str| -> ! {
        panic!("Navis: the table of `{resource}` edits `{name}` in its cells (`.editable()`), but {why}")
    };
    let Some(form) = form.filter(|_| edits) else {
        refuse(
            &first,
            "the resource has no form for a record, which a cell is saved through; name its `input = ..` or write its `update`, and leave out `without_edit()`",
        );
    };
    for column in editable {
        if let Some(why) = form.refuses_cell(&column.name) {
            refuse(&column.name, &why);
        }
    }
    if let Some(why) = asks_for_more::<R>("no cell could be saved") {
        refuse(&first, &why);
    }
}

/// What the form for a record asks for that no record gives, so that one sent with a single
/// field changed is never complete, `so`; `None` when it asks for nothing more.
fn asks_for_more<R: Queries + Access + Writes>(so: &str) -> Option<String> {
    // What the resource's `edit` gives only a record tells.
    if R::users().iter().any(|(function, _)| *function == "edit") {
        return None;
    }
    let input = R::inputs().1.map_or("the input struct", short_name);
    let fields = R::update_fields().unwrap_or_default();
    let field = fields.iter().find(|field| !FormSpec::<R::Model>::fills_itself(field))?;
    let name = field.name;
    Some(format!(
        "the form also asks for `{name}`, which no record gives, so {so}; make `{input}::{name}` an `Option`/`Sometimes`, or start it from the resource's `edit`"
    ))
}

/// Why a record of `R` can't be saved with only `field`, the column that ties it to its parent,
/// changed, or, when `detached`, emptied; `None` when it can.
pub(super) fn refuses_tie<R: Queries + Access + Writes>(
    form: Option<&FormSpec<R::Model>>,
    edits: bool,
    (field, detached): (&str, bool),
) -> Option<String> {
    let resource = short_name(std::any::type_name::<R>());
    let Some(form) = form.filter(|_| edits) else {
        return Some(format!(
            "`{resource}` has no form for a record, which its records are saved through; name its `input = ..` or write its `update`, and leave out `without_edit()`"
        ));
    };
    let input = R::inputs().1.map_or("the input struct", short_name);
    if let Some(why) = form.refuses_change(field) {
        return Some(format!(
            "`{field}` of `{resource}` ties its records to this one, and {why}"
        ));
    }
    if let Some(why) = asks_for_more::<R>("none of its records could be saved") {
        return Some(format!("`{resource}` saves them, and {why}"));
    }
    let fields = R::update_fields().unwrap_or_default();
    let optional = fields.iter().any(|known| known.name == field && known.optional);
    (detached && !optional).then(|| {
        format!(
            "a detached record has no parent, and `{input}::{field}` can't be empty; make it an `Option`, as the model's column is, or leave out `.detachable()`"
        )
    })
}

/// Keeps out of the records' default titles the columns that a rule of the table, the form or the
/// record's page keeps from some users.
pub(super) fn guard_titles<M: Model>(
    table: &TableSpec<M>,
    form: Option<&FormSpec<M>>,
    view: Option<&super::handle::ViewLayout<M>>,
) {
    let of_table = |name: &str| {
        table
            .columns()
            .iter()
            .any(|column| column.name == name && !column.rules.is_empty())
    };
    let columns = M::META
        .columns
        .iter()
        .map(|column| column.name)
        .filter(|name| of_table(name));
    let fields = form.into_iter().flat_map(FormSpec::rules).map(|(name, _)| name);
    let details = view.into_iter().flat_map(|(_, entries, _)| entries);
    let details = details.filter(|entry| !entry.rules.is_empty()).map(|entry| entry.name);
    crate::title::guard::<M>(columns.chain(fields).chain(details));
}

/// Stops at start when the resource asks for its record's page as its form shown disabled, but
/// has no form.
pub(super) fn check_view_style<R: Resource>(style: Option<crate::record_view::ViewStyle>, has_form: bool) {
    assert!(
        has_form || style != Some(crate::record_view::ViewStyle::DisabledForm),
        "Navis: `{}` shows its record's page as a disabled form (`ViewStyle::DisabledForm`), but it has no form; give it an `input = ..`, or leave the style out",
        short_name(std::any::type_name::<R>())
    );
}

/// Stops at start when the window of the resource's `what` names a placeholder nothing fills.
pub(super) fn check_window<R>(what: &str, window: Option<&crate::Window>) {
    if let Some((text, name)) = window.and_then(|window| window.unfilled(&["title", "label", "plural"])) {
        panic!(
            "Navis: the window of `{}`'s {what} says “{text}”, but `:{name}` names nothing; it may name :title, :label, :plural",
            short_name(std::any::type_name::<R>())
        );
    }
}

/// Stops at start when the resource lists [`Action::replicate`](crate::Action::replicate) but
/// creates no records, so the copy would have no form to open.
pub(super) fn check_replicate<R: Queries + Access + Writes>(actions: &Actions<R::Model>, creates: bool) {
    let replicates = actions.row.iter().any(|spec| matches!(spec.run, Run::Replicate(_)));
    assert!(
        !replicates || creates,
        "Navis: `{}` lists `Action::replicate()`, but it creates no records, so a copy has no form to open; give it a `store` or an `input = ..`",
        short_name(std::any::type_name::<R>())
    );
}

/// The built-in delete of one record, through the same API as an application's actions: the
/// resource's `destroy`, or the model's delete, and then the record's files.
fn delete<R: Queries + Access + Writes>(shelves: Vec<Shelf>, question: &str) -> Spec<R::Model> {
    let mut spec = action::Action::new("Delete")
        .icon(Icon::Trash)
        .color(Color::Danger)
        .confirm(question)
        .description("This record will be deleted permanently.")
        .permission(Permission::Delete)
        .into_spec();
    spec.needs = destroy_needs::<R>();
    spec.run = Run::One(Arc::new(
        move |parts: Parts, record: R::Model, _: Box<dyn Any + Send>| {
            let shelves = shelves.clone();
            Box::pin(async move {
                let parts = Some(parts);
                let gone = files_of::<R>(&record, &shelves);
                let key = list::key_of(&record);
                laravel::db::transaction(async |_| R::destroy(parts, record).await).await?;
                forget_files_of_gone::<R>(shelves, vec![(key, gone)]).await?;
                Ok(Done::notice("Deleted"))
            })
        },
    ));
    spec
}

/// The built-in delete of the selected records: the resource's `destroy` for each, or the
/// model's delete.
fn delete_many<R: Queries + Access + Writes>(shelves: Vec<Shelf>) -> Spec<R::Model> {
    let mut spec = action::Action::new("Delete")
        .icon(Icon::Trash)
        .color(Color::Danger)
        .confirm("Delete selected :plural")
        .description("The selected records will be deleted permanently.")
        .permission(Permission::Delete)
        .into_spec();
    spec.needs = destroy_needs::<R>();
    spec.run = Run::Many(Arc::new(
        move |parts: Parts, records: Vec<R::Model>, _: Box<dyn Any + Send>| {
            let shelves = shelves.clone();
            Box::pin(async move {
                let parts = Some(parts);
                // All or none: a record the database refuses keeps the others. Files go after
                // the commit, so a rollback never leaves a record without its files.
                let files: Vec<_> = records
                    .iter()
                    .map(|record| (list::key_of(record), files_of::<R>(record, &shelves)))
                    .collect();
                laravel::db::transaction(async |_| {
                    for record in records {
                        R::destroy(parts.clone(), record).await?;
                    }
                    Ok(())
                })
                .await?;
                forget_files_of_gone::<R>(shelves, files).await?;
                Ok(Done::notice("Deleted"))
            })
        },
    ));
    spec
}

/// What the resource's `destroy` takes besides its context, which the built-in delete runs it with.
fn destroy_needs<R: Access>() -> Vec<crate::parent::Need> {
    R::needs()
        .into_iter()
        .filter(|(function, _)| *function == "destroy")
        .map(|(_, need)| need)
        .collect()
}

/// Removes the files of the records `destroy` took away: those no longer there, by key. A
/// record a resource's `destroy` keeps, such as one it only archives, keeps its files.
pub(super) async fn forget_files_of_gone<R: Queries>(
    shelves: Vec<Shelf>,
    records: Vec<(String, Vec<(&'static str, String)>)>,
) -> laravel::Result<()> {
    let name = <R::Model as Model>::META.key.name();
    let mut files = Vec::new();
    for (key, of_record) in records {
        if of_record.is_empty() {
            continue;
        }
        let Some(key) = R::parse_key(&key) else {
            continue;
        };
        if R::query().filter(laravel::db::col(name).eq(key)).count().await? == 0 {
            files.extend(of_record);
        }
    }
    forget_files(shelves, files).await;
    Ok(())
}

/// The files a record points at, by field.
pub(super) fn files_of<R: Queries>(record: &R::Model, shelves: &[Shelf]) -> Vec<(&'static str, String)> {
    shelves
        .iter()
        .flat_map(|shelf| {
            let column = R::Model::META.columns.iter().find(|column| column.name == shelf.field);
            let value = column.and_then(|column| cell::read((column.value)(record)).1);
            stored_paths(value).into_iter().map(move |path| (shelf.field, path))
        })
        .collect()
}

/// Removes the files of deleted records from their disks.
async fn forget_files(shelves: Vec<Shelf>, files: Vec<(&'static str, String)>) {
    let uploads = Uploads::new(shelves, Vec::new(), Vec::new());
    for (field, path) in files {
        uploads.forget(field, &path).await;
    }
}

/// Where a file column says its files are: one path, or a JSON list of them.
pub(super) fn stored_paths(value: Option<cell::CellValue>) -> Vec<String> {
    match value {
        None => Vec::new(),
        Some(cell::CellValue::Json(serde_json::Value::Array(paths))) => paths
            .into_iter()
            .filter_map(|path| path.as_str().map(str::to_owned))
            .filter(|path| !path.is_empty())
            .collect(),
        Some(value) => {
            let path = value.plain();
            if path.is_empty() { Vec::new() } else { vec![path] }
        }
    }
}

/// The resource's form, checked. A column the model requires and the form doesn't fill can't be
/// told from one the application fills itself, so it is only reported, once, at start.
pub(super) fn checked_form<R: Queries + Access + Writes>(
    fields: Vec<Field>,
    (create_only, edit_only): Apart,
    relations: &[RelationSpec],
    changes: &[Arc<Changes<R::Model>>],
) -> FormSpec<R::Model> {
    let (store_input, update_input) = R::inputs();
    let mut inputs: Vec<&'static str> = store_input.into_iter().chain(update_input).collect();
    inputs.dedup();
    let generated = FormSpec::generated(fields, Some(relations.to_vec()), inputs)
        .apart(create_only, edit_only)
        .with_rows();
    let form = Changes::form(changes, R::form(Form::at(generated)))
        .finished()
        .checked();
    let resource = short_name(std::any::type_name::<R>());
    // A file field the attribute doesn't name would be dropped without a word, and a name that
    // isn't a file field can't be stored.
    for file in form.files() {
        assert!(
            R::files().contains(&file),
            "Navis: `{file}` of `{resource}`'s input is a file field; name it in the attribute: `files({file})`"
        );
    }
    for file in R::files() {
        assert!(
            form.files().any(|field| field == *file),
            "Navis: `files({file})` on `{resource}` names no `UploadedFile` field of its input"
        );
    }
    // `fields/{field}/pick` is where a picker's form goes without the script.
    for affix in form.affixes() {
        assert!(
            affix.spec.slug() != "pick",
            "Navis: the action `{}` on `{}` of `{resource}`'s form has the address `pick`, which a picker keeps; give it another label",
            affix.spec.label,
            affix.field
        );
    }
    let meta = &<R::Model as Model>::META;
    let missing: Vec<&str> = meta
        .columns
        .iter()
        .filter(|column| column.required && !form.names().any(|name| name == column.name))
        .map(|column| column.name)
        .collect();
    if !missing.is_empty() {
        tracing::warn!(
            model = meta.name,
            columns = missing.join(", "),
            "Navis: the form's input struct doesn't fill these required columns, so creating a record fails \
             unless the application sets them"
        );
    }
    form
}

/// The names of the fields only the form for a new record has, and of those only the form for
/// a record has.
type Apart = (Vec<&'static str>, Vec<&'static str>);

/// The fields of the forms for a new record and for a record as one form's: those of both input
/// structs, the first's first, with the names only the first has and only the second has.
pub(super) fn joined(created: Option<Vec<Field>>, edited: Option<Vec<Field>>) -> (Option<Vec<Field>>, Apart) {
    let (Some(mut fields), Some(edited)) = (created.clone(), edited.clone()) else {
        return (created.or(edited), (Vec::new(), Vec::new()));
    };
    let names = |fields: &[Field]| fields.iter().map(|field| field.name).collect::<Vec<_>>();
    let (create_names, edit_names) = (names(&fields), names(&edited));
    let create_only = create_names
        .iter()
        .copied()
        .filter(|name| !edit_names.contains(name))
        .collect();
    let edit_only: Vec<&'static str> = edit_names
        .iter()
        .copied()
        .filter(|name| !create_names.contains(name))
        .collect();
    fields.extend(edited.into_iter().filter(|field| edit_only.contains(&field.name)));
    (Some(fields), (create_only, edit_only))
}
