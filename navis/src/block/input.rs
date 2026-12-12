//! A form of the application's own input struct on a page: InputForm and its fields.

use super::*;

/// A form of the page's own, of the fields of the input struct `T`, and the handler that takes
/// what it sends, checked by `T`'s rules first, with what is wrong shown under its fields:
///
/// ```ignore
/// InputForm::new().run(send_message).field(CustomerMessage::body).textarea()
/// ```
///
/// `T` is the handler's last argument, so the form doesn't name it. `.fill(&settings)` starts
/// from the values of anything with fields of the same names, such as a model.
#[must_use]
pub struct InputForm<T> {
    form: crate::form::PageForm,
    settings: Block,
    input: std::marker::PhantomData<fn() -> T>,
}

impl<T: serde::de::DeserializeOwned> InputForm<T> {
    /// The form of `T`'s fields, empty; `.run(handler)` gives it its handler and `T`.
    ///
    /// `InputForm::<T>::new()` without `.run(..)` sends to the page's `submit`, which is
    /// deprecated: give the form its handler with `.run(..)`.
    pub fn new() -> Self {
        Self {
            form: crate::form::PageForm::of::<T>(),
            settings: Block::new("input-form"),
            input: std::marker::PhantomData,
        }
    }

    /// The handler that takes what the form sends: an `async fn` whose arguments are
    /// extractors, such as `RecordContext<User, Customer>` or `Inject<Mailer>`, and last the
    /// input struct `T`, returning `navis::Result<Done>`. The form's fields are `T`'s.
    ///
    /// A page may have several forms, each with its handler: a form sends its place among the
    /// page's forms, and only its own fields show what is wrong with what it sent.
    pub fn run<F, Args>(mut self, handler: F) -> Self
    where
        F: crate::page::SubmitHandler<Args, Input = T> + Clone + Sync,
    {
        self.form.run = Some(std::sync::Arc::new(move |parts, request| {
            handler.clone().call(parts, request)
        }));
        self.form.key = Some(handler_key(std::any::type_name::<F>()));
        self
    }

    /// The values it starts from, by field name: a model, an input struct or a map.
    ///
    /// # Panics
    ///
    /// When `values` doesn't serialize to a map of fields.
    pub fn fill(mut self, values: impl serde::Serialize) -> Self {
        match serde_json::to_value(values) {
            Ok(Value::Object(values)) => self.form.values = values,
            _ => panic!("Navis: a form is filled from something with fields, such as a struct"),
        }
        self
    }

    /// How many columns its fields are laid out in; the panel's otherwise.
    pub fn columns(mut self, columns: crate::Columns) -> Self {
        self.form.columns = Some(columns);
        self
    }

    /// The text of its button, `Save` by default.
    pub fn submit_label(mut self, text: impl Into<String>) -> Self {
        self.form.submit = Some(text.into());
        self
    }
}

impl<T: serde::de::DeserializeOwned> InputForm<T> {
    /// Names the field the options after it describe: `.field(Message::body).textarea()`.
    /// `#[derive(navis::Fields)]` on the input struct gives its fields these names.
    pub fn field<V>(mut self, field: InputField<T, V>) -> Self {
        self.form.select(field.name, std::any::type_name::<T>());
        self
    }

    /// The field's label, in place of its name in words.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.form.label(text.into());
        self
    }

    /// A line of help under the field.
    pub fn helper(mut self, text: impl Into<String>) -> Self {
        self.form.helper(text.into());
        self
    }

    /// What the empty field shows.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.form.placeholder(text.into());
        self
    }

    /// Edits the text in a box of several lines.
    pub fn textarea(mut self) -> Self {
        self.form.textarea();
        self
    }

    /// The field takes the form's whole width.
    pub fn wide(mut self) -> Self {
        self.form.wide();
        self
    }

    /// The field takes this many of its section's columns.
    ///
    /// # Panics
    ///
    /// When the page is drawn, if the field spans more columns than the form has.
    pub fn span(mut self, columns: crate::Columns) -> Self {
        self.form.span(columns);
        self
    }

    /// Starts a section at the field named next, under this heading.
    ///
    /// # Panics
    ///
    /// When the form is put on the page, if no field is named after it.
    pub fn section(mut self, heading: impl Into<String>) -> Self {
        self.form.section(heading.into());
        self
    }

    /// A line under the heading of the section just started.
    pub fn section_description(mut self, text: impl Into<String>) -> Self {
        self.form.section_description(text.into());
        self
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

impl<T: serde::de::DeserializeOwned> Default for InputForm<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> From<InputForm<T>> for Block {
    fn from(form: InputForm<T>) -> Self {
        form.form.check_sections();
        let mut block = form.settings;
        block.form = Some(std::sync::Arc::new(form.form));
        block
    }
}
