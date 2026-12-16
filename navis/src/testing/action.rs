//! An action run in a test.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::ops::Deref;
use std::panic::Location;
use std::pin::Pin;

use laravel::testing::TestResponse;

use super::{PanelTest, assert_invalid, assert_notice, fail, html, name_of};
use crate::action::ActionName;
use crate::resource::Kind;
use crate::{Resource, url};

/// An action to run: [`PanelTest::run`] and [`PanelTest::run_on`]. Awaiting it runs the action.
#[must_use = "an action runs when it is awaited"]
pub struct ActionRequest<R> {
    panel: PanelTest,
    kind: Kind,
    action: String,
    keys: Vec<String>,
    from: &'static Location<'static>,
    resource: PhantomData<fn() -> R>,
}

impl<R: Resource> ActionRequest<R> {
    #[track_caller]
    pub(super) fn on_one(panel: PanelTest, name: ActionName<R>, key: String) -> Self {
        Self::new(panel, Kind::Row, name, vec![key])
    }

    #[track_caller]
    pub(super) fn on_several(panel: PanelTest, name: ActionName<R>, keys: Vec<String>) -> Self {
        Self::new(panel, Kind::Bulk, name, keys)
    }

    #[track_caller]
    fn new(panel: PanelTest, kind: Kind, name: ActionName<R>, keys: Vec<String>) -> Self {
        Self {
            panel,
            kind,
            action: name.slug(),
            keys,
            from: Location::caller(),
            resource: PhantomData,
        }
    }

    async fn send(self) -> ActionResponse {
        let (_, resource) = self.panel.resource::<R>(self.from).await;
        if resource.action(self.kind, &self.action).is_none() {
            let (kind, other) = match self.kind {
                Kind::Row => ("row", "a bulk action runs with `run_on`"),
                Kind::Bulk => ("bulk", "a row action runs with `run`"),
            };
            let (name, action) = (name_of::<R>(), &self.action);
            fail(self.from, &format!("`{name}` has no {kind} action `{action}`; {other}"));
        }

        let list = url::list::<R>();
        let address = format!("{list}/{}/{}", self.kind.path(), self.action);
        let mut button: Vec<(String, String)> =
            self.keys.into_iter().map(|key| ("records[]".to_owned(), key)).collect();
        button.push(("back".to_owned(), list.to_string()));
        let mut answer = self.panel.post(&address).from(list.as_str()).form(button).await;

        // An action whose form has a page of its own leads there first.
        let own_page = answer
            .header("location")
            .filter(|_| answer.status().is_redirection())
            .filter(|location| location.split('?').next().is_some_and(|page| page.ends_with(&address)))
            .map(str::to_owned);
        if let Some(page) = own_page {
            answer = self.panel.get(&page).with_cookies_from(&answer).await;
        }
        // What it asks first is answered "yes".
        let question = html::form(&answer.text(), "nv-action-form").filter(|_| answer.status().is_success());
        if let Some(question) = question {
            let yes = self.panel.post(&question.action).with_cookies_from(&answer);
            answer = yes.from(&address).form(question.fields).await;
        }
        ActionResponse { response: answer }
    }
}

impl<R: Resource> IntoFuture for ActionRequest<R> {
    type Output = ActionResponse;
    type IntoFuture = Pin<Box<dyn Future<Output = ActionResponse> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}

/// The answer to an action, and the framework's [`TestResponse`] of it.
pub struct ActionResponse {
    response: TestResponse,
}

impl Deref for ActionResponse {
    type Target = TestResponse;

    fn deref(&self) -> &TestResponse {
        &self.response
    }
}

impl ActionResponse {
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

    /// Asserts that the action's own form refused each of `fields`, by its name in the action's
    /// input struct.
    ///
    /// # Panics
    ///
    /// When one wasn't refused, with those that were.
    #[track_caller]
    pub fn assert_invalid(&self, fields: &[&str]) -> &Self {
        assert_invalid(&self.response, fields);
        self
    }
}
