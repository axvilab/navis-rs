//! Helpers for an application's tests of its panel: they open its lists, fill in its forms and run
//! its actions over HTTP as a signed in user, through the framework's own test client.
//!
//! ```ignore
//! use navis::testing::PanelTesting;
//!
//! #[laravel::test]
//! async fn a_clerk_refunds_nothing(app: Application) -> laravel::Result<()> {
//!     let panel = app.panel_as(&clerk);
//!
//!     panel.list::<Orders>().tab("unpaid").filter(Order::status, [OrderStatus::Placed]).await
//!         .assert_shows([&placed])
//!         .assert_missing([&paid])
//!         .assert_column_missing(Order::margin_cents);
//!
//!     panel.create::<Orders>().fill(StoreOrder::number, "A-1").await.assert_invalid(&["customer_id"]);
//!     panel.edit::<Orders>(&order).fill(StoreOrder::note, "Call first").await.assert_saved();
//!     panel.run(REFUND, &order).await.assert_forbidden();
//!     panel.visit::<reports>().await.assert_ok();
//!     Ok(())
//! }
//! ```
//!
//! Nothing is faked: the panel's routes, policies, scopes and input structs answer as they answer a
//! browser without the script. Every answer is also the framework's
//! [`TestResponse`], with all of its assertions.

mod action;
mod form;
mod html;
mod list;

use std::panic::Location;
use std::sync::Arc;

use laravel::Application;
use laravel::auth::Authenticatable;
use laravel::testing::{MakesHttpRequests, TestRequest, TestResponse};
use serde_json::Value;

pub use self::action::{ActionRequest, ActionResponse};
#[doc(hidden)]
pub use self::form::{Filled, FilledWith, HasForm, NewRecord, SentAs, StoredRecord};
pub use self::form::{FormRequest, FormResponse};
#[doc(hidden)]
pub use self::list::{Asked, FilteredBy};
pub use self::list::{ListRequest, ListResponse};
use crate::Resource;
use crate::action::ActionName;
use crate::panel::State;
use crate::resource::AnyResource;
use crate::table::list::key_of;
use crate::url::{self, PageRoute};

/// Opens the panel of an application in a test.
pub trait PanelTesting {
    /// The panel as `user` sees it, signed in.
    ///
    /// Like the framework's [`acting_as`](TestRequest::acting_as), it takes the user as the test
    /// holds it: whether they may enter the panel is still asked.
    fn panel_as<U: Authenticatable>(&self, user: &U) -> PanelTest;
}

impl PanelTesting for Application {
    fn panel_as<U: Authenticatable>(&self, user: &U) -> PanelTest {
        let user = user.clone();
        PanelTest {
            app: self.clone(),
            sign_in: Arc::new(move |request| request.acting_as(&user)),
        }
    }
}

/// The panel as one user sees it: [`PanelTesting::panel_as`].
#[derive(Clone)]
pub struct PanelTest {
    app: Application,
    sign_in: Arc<dyn Fn(TestRequest) -> TestRequest + Send + Sync>,
}

impl PanelTest {
    /// The list of the resource `R`, as it opens.
    #[track_caller]
    pub fn list<R: Resource>(&self) -> ListRequest<R> {
        ListRequest::new(self.clone())
    }

    /// The form for a new record of `R`, sent as it opens but for the fields
    /// [filled](FormRequest::fill). When the form doesn't open for the user, the answer is the one
    /// its page gave, such as a 403.
    #[track_caller]
    pub fn create<R: Resource + HasForm<NewRecord>>(&self) -> FormRequest<R, NewRecord> {
        FormRequest::new(self.clone(), url::create::<R>())
    }

    /// The form of `record`, sent as it opens, with what the record holds, but for the fields
    /// [filled](FormRequest::fill). When the form doesn't open for the user, the answer is the one
    /// its page gave, such as a 403.
    #[track_caller]
    pub fn edit<R: Resource + HasForm<StoredRecord>>(&self, record: &R::Model) -> FormRequest<R, StoredRecord> {
        FormRequest::new(self.clone(), url::edit::<R>(record))
    }

    /// The page of `record`, or its form when `R` has no such page.
    #[track_caller]
    pub fn record<R: Resource>(&self, record: &R::Model) -> TestRequest {
        self.get(url::record::<R>(record).as_str())
    }

    /// A page of the application's own, by its function: `panel.visit::<reports>()`.
    #[track_caller]
    pub fn visit<P: PageRoute>(&self) -> TestRequest {
        self.get(url::page::<P>().as_str())
    }

    /// Runs the row action `name` on `record`, as its button does. An action that asks first is
    /// answered "yes", its form sent as it opens.
    ///
    /// The button isn't looked for: an action the user may not run is asked for all the same, and
    /// the answer is the server's, a 403.
    #[track_caller]
    pub fn run<R: Resource>(&self, name: ActionName<R>, record: &R::Model) -> ActionRequest<R> {
        ActionRequest::on_one(self.clone(), name, key_of(record))
    }

    /// Runs the bulk action `name` on `records`, as its button does with them selected; an action
    /// that asks first is answered "yes" as [`run`](Self::run) answers it.
    #[track_caller]
    pub fn run_on<'a, R: Resource>(
        &self,
        name: ActionName<R>,
        records: impl IntoIterator<Item = &'a R::Model>,
    ) -> ActionRequest<R> {
        ActionRequest::on_several(self.clone(), name, records.into_iter().map(key_of).collect())
    }

    #[track_caller]
    fn get(&self, address: &str) -> TestRequest {
        (self.sign_in)(self.app.get(address))
    }

    #[track_caller]
    fn post(&self, address: &str) -> TestRequest {
        (self.sign_in)(self.app.post(address))
    }

    /// The panel's settings and the resource `R` in it, for a request made at `from`.
    async fn resource<R: Resource>(&self, from: &Location<'_>) -> (State, Arc<dyn AnyResource>) {
        let state = State(Arc::clone(&self.app.resolve::<State>().await.0));
        match state.0.resources.get(url::slug::<R>()) {
            Some(resource) => {
                let resource = Arc::clone(resource);
                (state, resource)
            }
            None => fail(from, &format!("the panel has no resource `{}`", name_of::<R>())),
        }
    }
}

impl std::fmt::Debug for PanelTest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PanelTest").finish_non_exhaustive()
    }
}

/// The resource's name in code.
fn name_of<R>() -> &'static str {
    crate::resource::short_name(std::any::type_name::<R>())
}

/// Stops the test from inside a request, whose own line is the one that says nothing, at `from`, the
/// test's line.
fn fail(from: &Location<'_>, message: &str) -> ! {
    panic!("Navis: {message}\n\nat {from}")
}

/// An answer in short: its status, and where it leads when it is a redirect.
fn status_of(response: &TestResponse) -> String {
    match response
        .header("location")
        .filter(|_| response.status().is_redirection())
    {
        Some(location) => format!("{}, to {location}", response.status()),
        None => response.status().to_string(),
    }
}

/// The messages of the fields that broke their rules, by the fields' names: those a form's page
/// was sent back to with, or those the answer itself shows.
fn errors_of(response: &TestResponse) -> Vec<(String, String)> {
    let errors = response
        .session("errors.default")
        .filter(|errors| errors.as_object().is_some_and(|errors| !errors.is_empty()))
        .or_else(|| response.view_data("errors"));
    let message = |messages: &Value| match messages.get(0).unwrap_or(messages) {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let fields = errors.and_then(Value::as_object).into_iter().flatten();
    fields
        .map(|(field, messages)| (field.clone(), message(messages)))
        .collect()
}

/// The notices the next page shows.
fn notices_of(response: &TestResponse) -> Vec<crate::shell::Notice> {
    response
        .session(crate::shell::NOTICES_KEY)
        .and_then(|notices| serde_json::from_value(notices.clone()).ok())
        .unwrap_or_default()
}

/// What an answer says, for a failed assertion: its status, the fields that are wrong and the
/// notices. An error of the server is left to the framework, which names it.
#[track_caller]
fn outcome(response: &TestResponse) -> String {
    if response.status().is_server_error() {
        response.assert_successful();
    }
    let mut lines = vec![format!("the answer is {}", status_of(response))];
    lines.extend(
        errors_of(response)
            .iter()
            .map(|(field, message)| format!("`{field}`: {message}")),
    );
    lines.extend(notices_of(response).iter().map(|notice| {
        let body = notice
            .body
            .as_deref()
            .map(|body| format!(" {body}"))
            .unwrap_or_default();
        format!("notice: {}{body}", notice.title)
    }));
    lines.join("\n  ")
}

#[track_caller]
fn assert_invalid(response: &TestResponse, fields: &[&str]) {
    let errors = errors_of(response);
    let missing: Vec<&str> = fields
        .iter()
        .copied()
        .filter(|field| errors.iter().all(|(wrong, _)| wrong != field))
        .collect();
    assert!(
        !errors.is_empty() && missing.is_empty(),
        "Navis: expected the form to refuse {}\n\n  {}",
        match missing.is_empty() {
            true => "something".to_owned(),
            false => listed(&missing),
        },
        outcome(response)
    );
}

#[track_caller]
fn assert_notice(response: &TestResponse, text: &str) {
    let says = |part: &str| part.contains(text);
    assert!(
        notices_of(response)
            .iter()
            .any(|notice| says(&notice.title) || notice.body.as_deref().is_some_and(says)),
        "Navis: expected a notice that says \"{text}\"\n\n  {}",
        outcome(response)
    );
}

/// `names` in code quotes, `nothing` for none.
fn listed<T: std::fmt::Display>(names: &[T]) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match names.is_empty() {
        true => "nothing".to_owned(),
        false => names.join(", "),
    }
}
