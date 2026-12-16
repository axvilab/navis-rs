//! A resource's form in a test: opened, filled in and sent.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::ops::Deref;
use std::panic::Location;
use std::pin::Pin;

use laravel::http::UploadedFile;
use laravel::http::client::Attachment;
use laravel::testing::TestResponse;
use laravel::validation::Sometimes;
use serde::Serialize;
use serde_json::Value;

use super::{PanelTest, assert_invalid, assert_notice, fail, html, listed, name_of, notices_of, outcome};
use crate::i18n::Names;
use crate::value::Holds;
use crate::{Color, InputField, PanelAddress, Resource};

/// Tells [`HasForm`] and [`SentAs`] the form for a new record.
#[doc(hidden)]
pub struct NewRecord;

/// Tells [`HasForm`] and [`SentAs`] the form of a record there is.
#[doc(hidden)]
pub struct StoredRecord;

/// A resource with the form `F`, which `#[navis::resource]` says.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no such form",
    label = "a resource without this form",
    note = "`create` needs a form for new records and `edit` one for a record: name the resource's `input = ..`, or write its `store` or `update`"
)]
pub trait HasForm<F> {}

/// A resource whose form `F` is sent as the input struct `I`, which `#[navis::resource]` says.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "this form of `{Self}` isn't sent as `{I}`",
    label = "a field of another input struct",
    note = "fill in the fields of the struct the form is sent as, which `input = ..` names"
)]
pub trait SentAs<F, I>: HasForm<F> {}

/// A form to fill in and send: [`PanelTest::create`] and [`PanelTest::edit`]. Awaiting it opens the
/// form's page and sends what the form holds, as a browser does: hidden fields too, an unticked
/// box as unticked, and the rows of a has-many.
#[must_use = "a form is sent when it is awaited"]
pub struct FormRequest<R, F> {
    panel: PanelTest,
    page: PanelAddress,
    filled: Vec<(&'static str, Filled)>,
    from: &'static Location<'static>,
    form: PhantomData<fn() -> (R, F)>,
}

impl<R: Resource, F: 'static> FormRequest<R, F> {
    #[track_caller]
    pub(super) fn new(panel: PanelTest, page: PanelAddress) -> Self {
        Self {
            panel,
            page,
            filled: Vec::new(),
            from: Location::caller(),
            form: PhantomData,
        }
    }

    /// Puts `value` in the field `field`, in place of what the form opens with. The value is one the
    /// input struct holds, of the field's own type, and is typed as the form shows it: an amount
    /// of cents in whole units, a moment on the panel's clock. Text may be given as a `&str`, and a
    /// file as the framework's [`Attachment`]:
    ///
    /// ```ignore
    /// .fill(StoreProduct::price_cents, 1_999)
    /// .fill(StoreProduct::status, Status::Active)
    /// .fill(StoreProduct::photo, Attachment::fake_image("lamp.png", 40, 40))
    /// ```
    ///
    /// Awaiting the form panics when it doesn't let the user fill in the field: there is no such
    /// field for them, or it is switched off.
    ///
    /// # Panics
    ///
    /// When the value can't be written as JSON, which the form is filled from.
    #[track_caller]
    pub fn fill<I, T, V, K>(mut self, field: InputField<I, T>, value: V) -> Self
    where
        R: SentAs<F, I>,
        T: FilledWith<V, K>,
    {
        match T::filled(value) {
            Ok(value) => self.filled.push((field.name(), value)),
            Err(error) => panic!(
                "Navis: the value given for `{}` can't be written: {error}",
                field.name()
            ),
        }
        self
    }

    async fn send(self) -> FormResponse {
        let address = self.page.as_str();
        let page = self.panel.get(address).await;
        // Who may not open the form has nothing to send.
        let Some(form) = html::form(&page.text(), "nv-page-form").filter(|_| page.status().is_success()) else {
            return FormResponse { response: page };
        };
        let (state, resource) = self.panel.resource::<R>(self.from).await;
        let lang = page.view_data("lang").and_then(Value::as_str).unwrap_or("en");
        let names = Names {
            i18n: &state.0.i18n,
            lang,
        };

        let offered = fields_of(&page);
        let mut sent = form.fields;
        let mut files = Vec::new();
        for (field, filled) in self.filled {
            if !offered.iter().any(|name| name == field) {
                let resource = name_of::<R>();
                let offered = listed(&offered);
                fail(
                    self.from,
                    &format!("the form of `{resource}` has no field `{field}` this user may fill in; it has {offered}"),
                );
            }
            match filled {
                Filled::Value(value) => {
                    // All of its boxes: `tags`, `tags[]`, `lines[0][quantity]`.
                    sent.retain(|(name, _)| name != field && !name.starts_with(&format!("{field}[")));
                    // A morph-to's key is picked among the records of the kind the form sends.
                    let picked_for = format!("{}[{field}]", crate::form::PICKED_KIND);
                    sent.retain(|(name, _)| *name != picked_for);
                    sent.extend(resource.typed(field, &value, &names, &state.0.timezone));
                }
                Filled::File(file) => files.push((field.to_owned(), file)),
                Filled::Files(several) => {
                    files.extend(several.into_iter().map(|file| (format!("{field}[]"), file)));
                }
            }
        }

        let mut request = self
            .panel
            .post(&form.action)
            .with_cookies_from(&page)
            .from(address)
            .form(sent);
        for (name, file) in files {
            request = request.attach(&name, file);
        }
        FormResponse {
            response: request.await,
        }
    }
}

/// The fields the form on `page` lets its user fill in.
fn fields_of(page: &TestResponse) -> Vec<String> {
    let sections = page.view_data("sections").and_then(Value::as_array);
    sections
        .into_iter()
        .flatten()
        .filter_map(|section| section["fields"].as_array())
        .flatten()
        .filter(|field| field["disabled"] != true)
        // A morph-to's draws two: what its record is, and the record.
        .flat_map(|field| [&field["name"], &field["kind"]["name"]])
        .filter_map(|name| name.as_str().map(str::to_owned))
        .collect()
}

impl<R: Resource, F: 'static> IntoFuture for FormRequest<R, F> {
    type Output = FormResponse;
    type IntoFuture = Pin<Box<dyn Future<Output = FormResponse> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}

/// The answer to a form sent, and the framework's [`TestResponse`] of it.
pub struct FormResponse {
    response: TestResponse,
}

impl Deref for FormResponse {
    type Target = TestResponse;

    fn deref(&self) -> &TestResponse {
        &self.response
    }
}

impl FormResponse {
    /// Asserts that the record was saved: the panel goes on to the next page and says so there.
    ///
    /// # Panics
    ///
    /// When it wasn't, with what the form refused.
    #[track_caller]
    pub fn assert_saved(&self) -> &Self {
        let said = notices_of(&self.response)
            .iter()
            .any(|notice| notice.color == Color::Success);
        assert!(
            self.response.status().is_redirection() && said,
            "Navis: expected the form to be saved\n\n  {}",
            outcome(&self.response)
        );
        self
    }

    /// Asserts that the form refused each of `fields`, by its name in the input struct; a field of a
    /// row as `lines.0.quantity`. Other fields may be refused too.
    ///
    /// # Panics
    ///
    /// When one wasn't refused, with those that were.
    #[track_caller]
    pub fn assert_invalid(&self, fields: &[&str]) -> &Self {
        assert_invalid(&self.response, fields);
        self
    }

    /// Asserts that the next page shows a notice whose title or body has `text` in it.
    ///
    /// # Panics
    ///
    /// When none does, with the notices there are.
    #[track_caller]
    pub fn assert_notice(&self, text: &str) -> &Self {
        assert_notice(&self.response, text);
        self
    }
}

/// What a field is filled with.
#[doc(hidden)]
pub enum Filled {
    Value(Value),
    File(Attachment),
    Files(Vec<Attachment>),
}

/// A field's type that [`FormRequest::fill`] puts a `V` in: `K` tells how, and the compiler finds
/// it.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "a field of `{Self}` can't be filled with `{V}`",
    label = "a value of another type",
    note = "give a value of the field's own type, which derives `serde::Serialize`, or of the type inside its `Option`; a `&str` for a `String`, and an `Attachment` for an `UploadedFile`"
)]
pub trait FilledWith<V, K> {
    fn filled(value: V) -> Result<Filled, serde_json::Error>;
}

/// Tells [`FilledWith`] a value of the field's own type.
#[doc(hidden)]
pub struct OwnValue;

/// Tells [`FilledWith`] a value inside a `Sometimes`, which `K` fills.
#[doc(hidden)]
pub struct InSometimes<K>(PhantomData<K>);

/// Tells [`FilledWith`] a file.
#[doc(hidden)]
pub struct AFile;

impl<T: Holds<V>, V: Serialize> FilledWith<V, OwnValue> for T {
    fn filled(value: V) -> Result<Filled, serde_json::Error> {
        serde_json::to_value(value).map(Filled::Value)
    }
}

impl<T: FilledWith<V, K>, V, K> FilledWith<V, InSometimes<K>> for Sometimes<T> {
    fn filled(value: V) -> Result<Filled, serde_json::Error> {
        T::filled(value)
    }
}

impl FilledWith<Attachment, AFile> for UploadedFile {
    fn filled(file: Attachment) -> Result<Filled, serde_json::Error> {
        Ok(Filled::File(file))
    }
}

impl FilledWith<Vec<Attachment>, AFile> for Vec<UploadedFile> {
    fn filled(files: Vec<Attachment>) -> Result<Filled, serde_json::Error> {
        Ok(Filled::Files(files))
    }
}

impl<T: FilledWith<V, AFile>, V> FilledWith<V, AFile> for Option<T> {
    fn filled(files: V) -> Result<Filled, serde_json::Error> {
        T::filled(files)
    }
}
