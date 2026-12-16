//! A field of a record's form as a cell of the table edits it: which fields can be, the control
//! and what it starts with.

use std::fmt::Debug;

use super::*;

/// The controls a cell has room for, as the form's template names them.
const IN_A_CELL: [&str; 4] = ["checkbox", "select", "text", "number"];

impl<M: Model + Debug> FormSpec<M> {
    /// Why the form for a record sends no field `name`, as a message at start says it; `None` when
    /// it sends one.
    pub(crate) fn refuses_change(&self, name: &str) -> Option<String> {
        let Some(spec) = self.fields.iter().find(|spec| spec.field.name == name) else {
            return Some("the form's input struct has no such field".to_owned());
        };
        if let Some(per_form) = spec.per_form.filter(|per_form| !per_form.sends(true)) {
            return Some(format!("the edit form doesn't send it (`.{}()`)", per_form.method()));
        }
        self.create_only
            .contains(&name)
            .then(|| "only the form for a new record has the field".to_owned())
    }

    /// Why no cell can edit the field `name`, as a message at start says it; `None` when one can.
    pub(crate) fn refuses_cell(&self, name: &str) -> Option<String> {
        if let Some(why) = self.refuses_change(name) {
            return Some(why);
        }
        let spec = self.fields.iter().find(|spec| spec.field.name == name)?;
        // A cell changes one field, and these only fit each other.
        if let Some(depends) = &spec.depends {
            let other = depends.other;
            return Some(format!(
                "its options depend on `{other}`; change them together in the form"
            ));
        }
        let waits = |spec: &&FieldSpec| spec.depends.as_ref().is_some_and(|depends| depends.other == name);
        if let Some(waiting) = self.fields.iter().find(waits) {
            let waiting = waiting.field.name;
            return Some(format!(
                "the options of `{waiting}` depend on it; change them together in the form"
            ));
        }
        if self.picker(name, PickerDefaults::default(), None).is_some() {
            return Some("the form picks a related record there; change it in the form".to_owned());
        }
        let drawn = spec.fills().map(|kind| kind.name());
        (!drawn.is_some_and(|drawn| IN_A_CELL.contains(&drawn))).then(|| {
            "a cell has no control for it: it edits a yes or no, an enum's value, a line of text, a number or an amount of money; change the rest in the form".to_owned()
        })
    }

    /// The fields the form for a record sends with nothing changed: a password is sent only once
    /// it is typed.
    pub(crate) fn sent_unchanged(&self, withheld: &WithheldFields) -> Vec<&'static str> {
        let (unsent, passwords) = (self.unsent(true, withheld), self.password_fields());
        self.names()
            .filter(|name| !unsent.contains(name) && !passwords.contains(name))
            .collect()
    }

    /// The control of the field `name` in a cell, empty, called `label`.
    pub(crate) fn cell_control(
        &self,
        name: &str,
        label: String,
        names: &Names<'_>,
        zone: &TimeZone,
    ) -> Option<FieldView> {
        let spec = self.fields.iter().find(|spec| spec.field.name == name)?;
        let mut view = field_view(spec, None, names, zone);
        view.label = label;
        // However the form lays its choices out, a cell has a select.
        if matches!(view.control, "radio" | "buttons") {
            view.control = "select";
            view.options.retain(|choice| !choice.value.is_empty());
        }
        Some(view)
    }

    /// What the control of the field `name` starts with for `record`, as the form's does.
    pub(crate) fn cell_value(&self, record: &M, name: &str, cx: &FieldContext<'_>) -> String {
        let spec = self.fields.iter().find(|spec| spec.field.name == name);
        let kind = spec.and_then(FieldSpec::fills);
        match (column_value(record, name), kind) {
            (Some(value), Some(kind)) => kind.fill(&value, &FieldContext { name, ..*cx }),
            _ => String::new(),
        }
    }

    /// The fields that wait for another ([`Form::visible_when`]) and that the form for `record`
    /// hides, so it doesn't send them.
    pub(crate) fn hidden_for(
        &self,
        record: &M,
        withheld: &WithheldFields,
        names: &Names<'_>,
        zone: &TimeZone,
    ) -> Vec<&'static str> {
        starting(self, withheld, Some(record), None, names, zone)
            .into_iter()
            .flat_map(|section| section.fields)
            .filter(|field| field.when.as_ref().is_some_and(|when| !when.starts_shown()))
            .map(|field| field.name)
            .collect()
    }
}
