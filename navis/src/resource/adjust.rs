//! Changing a resource from outside its `impl`: a plugin by its own settings, an application what
//! a plugin brings.

use std::marker::PhantomData;

use super::*;
use crate::PanelUser;
use crate::page::PageContext;

type Change<T> = Box<dyn Fn(T) -> T + Send + Sync>;
type Rights<M> = Box<dyn for<'a> Fn(&'a Request, Operation<'a, M>) -> Boxed<'a, Answer> + Send + Sync>;

/// Changes to the resource `R` of a panel of users of type `U`, made over what the resource says
/// itself. See [`Panel::adjust`](crate::Panel::adjust).
#[must_use]
pub struct Adjust<R: Resource, U> {
    changes: Changes<R::Model>,
    user: PhantomData<fn() -> U>,
}

/// What an [`Adjust`] holds, the panel's type of user forgotten.
pub(super) struct Changes<M: Model> {
    pub(super) label: Option<String>,
    pub(super) plural: Option<String>,
    table: Option<Change<Table<M>>>,
    pub(super) form: Option<Change<Form<M>>>,
    actions: Option<Change<Actions<M>>>,
    rights: Option<Rights<M>>,
}

/// The changes to one resource, as the panel keeps them until the resource is built.
pub(crate) struct Adjusted {
    resource: TypeId,
    /// The resource's whole path, for a message.
    name: &'static str,
    changes: Box<dyn Any + Send + Sync>,
}

/// An `async fn` that says who may do what with a resource, as the resource's own `allowed` does.
#[diagnostic::on_unimplemented(
    message = "`{Self}` doesn't say who may do what in a panel whose users are `{U}`",
    label = "not an `allowed` of this resource",
    note = "write it as a function: `async fn rights(cx: &PageContext<{U}>, operation: Operation<'_, {M}>) -> bool`; `Access` or a `navis::Result` of either will do too"
)]
pub trait Allows<'a, U: PanelUser + 'a, M: 'a>: Fn(&'a PageContext<U>, Operation<'a, M>) -> Self::Deciding {
    #[doc(hidden)]
    type Deciding: Future<Output = Self::Answer> + Send;
    #[doc(hidden)]
    type Answer: Allowance;
}

impl<'a, U: PanelUser + 'a, M: 'a, F, D> Allows<'a, U, M> for F
where
    F: Fn(&'a PageContext<U>, Operation<'a, M>) -> D,
    D: Future + Send,
    D::Output: Allowance,
{
    type Deciding = D;
    type Answer = D::Output;
}

impl<R: Resource, U: PanelUser> Adjust<R, U> {
    const fn new() -> Self {
        Self {
            changes: Changes {
                label: None,
                plural: None,
                table: None,
                form: None,
                actions: None,
                rights: None,
            },
            user: PhantomData,
        }
    }

    /// What one record is called, in place of the resource's `LABEL`.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.changes.label = Some(label.into());
        self
    }

    /// What the resource is called in the menu and above its list, in place of its
    /// `PLURAL_LABEL`.
    pub fn plural_label(mut self, label: impl Into<String>) -> Self {
        self.changes.plural = Some(label.into());
        self
    }

    /// Changes the table the resource's own `table` returns:
    ///
    /// ```ignore
    /// log.table(|table| table.column(Activity::by).per_page(50))
    /// ```
    pub fn table<C: crate::table::Complete>(
        mut self,
        change: impl Fn(Table<R::Model>) -> Table<R::Model, C> + Send + Sync + 'static,
    ) -> Self {
        self.changes.table = Some(Box::new(move |table| change(table).settled()));
        self
    }

    /// Changes the form the resource's own `form` returns.
    pub fn form<C: crate::form::Complete>(
        mut self,
        change: impl Fn(Form<R::Model>) -> Form<R::Model, C> + Send + Sync + 'static,
    ) -> Self {
        self.changes.form = Some(Box::new(move |form| change(form).settled()));
        self
    }

    /// Changes the actions the resource's own `actions` returns: adds some after them, or takes
    /// the built-in ones away.
    ///
    /// ```ignore
    /// log.actions(|actions| actions.row(Action::new("Sign").on_record().run(sign)).without_delete())
    /// ```
    pub fn actions(mut self, change: impl Fn(Actions<R::Model>) -> Actions<R::Model> + Send + Sync + 'static) -> Self {
        self.changes.actions = Some(Box::new(change));
        self
    }

    /// Who may do what, in place of the resource's own `allowed` or policy:
    ///
    /// ```ignore
    /// async fn audit(cx: &PageContext<User>, operation: Operation<'_, Activity>) -> bool {
    ///     cx.user().is_admin && !matches!(operation, Operation::Delete(_))
    /// }
    ///
    /// log.allowed(audit)
    /// ```
    pub fn allowed<F>(mut self, rights: F) -> Self
    where
        F: for<'a> Allows<'a, U, R::Model> + Copy + Send + Sync + 'static,
    {
        self.changes.rights = Some(Box::new(move |request, operation| {
            Box::pin(async move {
                let Some(cx) = crate::page::page_context::<U>(request).await? else {
                    return Ok(refusal::no());
                };
                rights(&cx, operation).await.answer()
            })
        }));
        self
    }
}

impl Adjusted {
    pub(crate) fn of<R: Resource, U: PanelUser>(adjust: impl FnOnce(Adjust<R, U>) -> Adjust<R, U>) -> Self {
        Self {
            resource: TypeId::of::<R>(),
            name: std::any::type_name::<R>(),
            changes: Box::new(Arc::new(adjust(Adjust::new()).changes)),
        }
    }

    /// Stops the start when the resource isn't among `resources`.
    pub(super) fn check(&self, resources: &BTreeMap<String, Arc<dyn AnyResource>>) {
        let name = short_name(self.name);
        let from = self.name.split("::").next().unwrap_or_default();
        assert!(
            resources
                .values()
                .any(|resource| resource.info().resource == self.resource),
            "Navis: `adjust` changes `{name}`, which this panel doesn't have; add the plugin of `{from}` that brings it, or take the `adjust` away"
        );
    }
}

/// The changes to `R` among all, in the order they are made.
pub(super) fn changes_of<R: Resource>(adjusted: &[&Adjusted]) -> Vec<Arc<Changes<R::Model>>> {
    adjusted
        .iter()
        .filter(|one| one.resource == TypeId::of::<R>())
        .filter_map(|one| one.changes.downcast_ref::<Arc<Changes<R::Model>>>().cloned())
        .collect()
}

impl<M: Model> Changes<M> {
    /// The table `own` with every change made to it.
    pub(super) fn table<C>(all: &[Arc<Self>], own: Table<M, C>) -> Table<M> {
        all.iter()
            .filter_map(|changes| changes.table.as_ref())
            .fold(own.settled(), |table, change| change(table))
    }

    /// The form `own` with every change made to it.
    pub(super) fn form<C>(all: &[Arc<Self>], own: Form<M, C>) -> Form<M> {
        all.iter()
            .filter_map(|changes| changes.form.as_ref())
            .fold(own.settled(), |form, change| change(form))
    }

    /// The actions `own` with every change made to them.
    pub(super) fn actions(all: &[Arc<Self>], own: Actions<M>) -> Actions<M> {
        all.iter()
            .filter_map(|changes| changes.actions.as_ref())
            .fold(own, |actions, change| change(actions))
    }

    /// What the last change that names it says.
    pub(super) fn last<T: Clone>(all: &[Arc<Self>], named: impl Fn(&Self) -> Option<&T>) -> Option<T> {
        all.iter().rev().find_map(|changes| named(changes)).cloned()
    }

    /// Who may do what, when a change says: the last one that does.
    pub(super) fn rights(all: &[Arc<Self>]) -> Option<&Rights<M>> {
        all.iter().rev().find_map(|changes| changes.rights.as_ref())
    }
}
