//! A resource's list in a test.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::ops::Deref;
use std::panic::Location;
use std::pin::Pin;
use std::sync::Arc;

use laravel::model::Model;
use laravel::testing::TestResponse;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::Value;

use super::{PanelTest, fail, listed, name_of, status_of};
use crate::action::slug_of;
use crate::resource::Relating;
use crate::table::cursor::{OnFilter, OnManyToManyFilter, OnRelatedFilter};
use crate::table::filter::Starts;
use crate::table::list::key_of;
use crate::table::{ColumnOf, FilterOf, value_text};
use crate::value::{FilterRange, Holds, Ranged};
use crate::{Resource, url};

/// A resource's list to open: [`PanelTest::list`]. Awaiting it sends the request.
#[must_use = "a request is sent when it is awaited"]
pub struct ListRequest<R> {
    panel: PanelTest,
    tab: Option<String>,
    filters: Vec<(&'static str, Starts)>,
    from: &'static Location<'static>,
    resource: PhantomData<fn() -> R>,
}

impl<R: Resource> ListRequest<R> {
    #[track_caller]
    pub(super) fn new(panel: PanelTest) -> Self {
        Self {
            panel,
            tab: None,
            filters: Vec::new(),
            from: Location::caller(),
            resource: PhantomData,
        }
    }

    /// With the tab `label` open, by its label in the table or its name in the address: `"Not
    /// paid"` and `"not-paid"` are the same one.
    ///
    /// Awaiting the list panics when the table has no such tab.
    pub fn tab(mut self, label: &str) -> Self {
        self.tab = Some(slug_of(label));
        self
    }

    /// With the filter of `column` set, named as the table names it: a column of the model or a
    /// relation. The filters the list opens with stay, as they stay for the user.
    ///
    /// A filter of choices, of text or of yes and no takes its values, one of numbers or dates a
    /// range, whole numbers in the column's own units, and a relation the related records, or
    /// `[true]` and `[false]` for whether there are any:
    ///
    /// ```ignore
    /// .filter(Order::status, [OrderStatus::Placed, OrderStatus::Paid])
    /// .filter(Order::total_cents, 10_000..)
    /// .filter(Order::placed_at, date(2026, 5, 1)..=date(2026, 5, 31))
    /// .filter(Order::customer, [&customer])
    /// ```
    ///
    /// Awaiting the list panics when the table has no such filter, or it can't be set so.
    #[track_caller]
    pub fn filter<X, V, K, W>(mut self, column: X, values: V) -> Self
    where
        R: Relating,
        X: FilterOf<R::Model, K>,
        X::Cursor: FilteredBy<V, W>,
    {
        let name = match column.filter(&R::declared()) {
            Ok(filter) => filter.name(),
            Err(why) => panic!("Navis: the filter given for `{}` {why}", name_of::<R>()),
        };
        self.filters.push((name, X::Cursor::asked(values).0));
        self
    }

    async fn send(self) -> ListResponse<R> {
        let list = url::list::<R>();
        let (state, resource) = self.panel.resource::<R>(self.from).await;
        let today = state.0.timezone.to_datetime(Timestamp::now()).date();
        let address = match resource.narrowed(self.tab.as_deref(), &self.filters, today) {
            // Untouched, it is what the menu leads to.
            Ok(_) if self.tab.is_none() && self.filters.is_empty() => list.to_string(),
            Ok(state) => state.url(list.as_str()),
            Err(why) => fail(self.from, &format!("the table of `{}` {why}", name_of::<R>())),
        };
        ListResponse {
            response: self.panel.get(&address).await,
            resource: PhantomData,
        }
    }
}

impl<R: Resource> IntoFuture for ListRequest<R> {
    type Output = ListResponse<R>;
    type IntoFuture = Pin<Box<dyn Future<Output = ListResponse<R>> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}

/// A list as the user sees it, and the framework's [`TestResponse`] of it.
pub struct ListResponse<R> {
    response: TestResponse,
    resource: PhantomData<fn() -> R>,
}

impl<R> Deref for ListResponse<R> {
    type Target = TestResponse;

    fn deref(&self) -> &TestResponse {
        &self.response
    }
}

impl<R: Resource> ListResponse<R> {
    /// Asserts that each of `records` has a row on the page, by its key.
    ///
    /// # Panics
    ///
    /// When one has none, or the answer isn't the list.
    #[track_caller]
    pub fn assert_shows<'a>(&self, records: impl IntoIterator<Item = &'a R::Model>) -> &Self {
        let shown = self.keys();
        let missing: Vec<String> = records
            .into_iter()
            .map(key_of)
            .filter(|key| !shown.contains(key))
            .collect();
        assert!(
            missing.is_empty(),
            "Navis: the list of `{}` doesn't show {}; it shows {}{}",
            name_of::<R>(),
            listed(&missing),
            listed(&shown),
            if self.goes_on() { " on this page of several" } else { "" },
        );
        self
    }

    /// Asserts that none of `records` has a row in the list, by its key. The list has to fit on
    /// one page: on a page of several a record without a row may be on another.
    ///
    /// # Panics
    ///
    /// When one has a row, the list goes on to another page, or the answer isn't the list.
    #[track_caller]
    pub fn assert_missing<'a>(&self, records: impl IntoIterator<Item = &'a R::Model>) -> &Self {
        let shown = self.keys();
        let there: Vec<String> = records
            .into_iter()
            .map(key_of)
            .filter(|key| shown.contains(key))
            .collect();
        assert!(
            there.is_empty(),
            "Navis: the list of `{}` shows {}, which should be missing; it shows {}",
            name_of::<R>(),
            listed(&there),
            listed(&shown),
        );
        assert!(
            !self.goes_on(),
            "Navis: this page of the list of `{}` doesn't show them, but the list goes on to others; narrow it with `.tab(..)` or `.filter(..)`, or make fewer records",
            name_of::<R>(),
        );
        self
    }

    /// Asserts that the table has no column `column` for the user: the model's column, or a
    /// relation. One the user only hid from view counts as there, since they may show it again.
    ///
    /// # Panics
    ///
    /// When the table has it, or the answer isn't the list.
    #[track_caller]
    pub fn assert_column_missing<X, K>(&self, column: X) -> &Self
    where
        R: Relating,
        X: ColumnOf<R::Model, K>,
    {
        let name = match column.named(&R::declared()) {
            Ok(column) => column.name(),
            Err(why) => panic!("Navis: the column given for `{}` {why}", name_of::<R>()),
        };
        let columns = names_in(&self.table()["columns"], "name");
        assert!(
            columns.iter().all(|column| column != name),
            "Navis: the list of `{}` has the column `{name}`; its columns are {}",
            name_of::<R>(),
            listed(&columns),
        );
        self
    }

    /// The keys of the records in the rows.
    #[track_caller]
    fn keys(&self) -> Vec<String> {
        names_in(&self.table()["rows"], "key")
    }

    /// Whether the list has another page.
    #[track_caller]
    fn goes_on(&self) -> bool {
        let pages = &self.table()["pagination"];
        !pages["next_url"].is_null() || !pages["previous_url"].is_null()
    }

    /// The table the page is drawn from.
    #[track_caller]
    fn table(&self) -> &Value {
        match self.response.view_data("table") {
            Some(table) => table,
            None => panic!(
                "Navis: expected the list of `{}`, but the answer is {}",
                name_of::<R>(),
                status_of(&self.response)
            ),
        }
    }
}

/// The text `field` of each of `items`.
fn names_in(items: &Value, field: &str) -> Vec<String> {
    let items = items.as_array().into_iter().flatten();
    items
        .filter_map(|item| item[field].as_str().map(str::to_owned))
        .collect()
}

/// What a filter asks for, as a test sets it.
#[doc(hidden)]
pub struct Asked(Starts);

/// The state of a table's chain after a filter whose filter [`ListRequest::filter`] sets to `V`:
/// `K` tells how, and the compiler finds it.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "this filter can't be set to `{V}`",
    label = "not values of this filter",
    note = "a filter takes values of its column's own type, `[OrderStatus::Placed]`; one of numbers or dates a range with its ends in it, `10_000..` or `from..=to`; one of a relation the related records, `[&customer]`, or `[true]` for whether there are any"
)]
pub trait FilteredBy<V, K> {
    fn asked(values: V) -> Asked;
}

/// Tells [`FilteredBy`] the values of a column.
#[doc(hidden)]
pub struct ByValues;

/// Tells [`FilteredBy`] a range of a column's values.
#[doc(hidden)]
pub struct ByRange;

/// Tells [`FilteredBy`] related records.
#[doc(hidden)]
pub struct ByRecords;

/// Tells [`FilteredBy`] whether there are related records.
#[doc(hidden)]
pub struct ByPresence;

impl<T: Holds<V>, V: Serialize, const N: usize> FilteredBy<[V; N], ByValues> for OnFilter<T> {
    fn asked(values: [V; N]) -> Asked {
        Asked(Starts::Values(values.into_iter().map(value_text).collect()))
    }
}

impl<T: Ranged, V: FilterRange<T::End>> FilteredBy<V, ByRange> for OnFilter<T> {
    fn asked(values: V) -> Asked {
        let (from, to) = values.ends();
        let ends = (from.map(|from| from.to_string()), to.map(|to| to.to_string()));
        Asked(Starts::Range(Arc::new(move |_| ends.clone())))
    }
}

/// The related records a relation's filter picks, and whether there are any.
macro_rules! filtered_by_relation {
    ($($cursor:ident),*) => {$(
        impl<M: Model, const N: usize> FilteredBy<[&M; N], ByRecords> for $cursor<M> {
            fn asked(records: [&M; N]) -> Asked {
                Asked(Starts::Values(records.into_iter().map(key_of).collect()))
            }
        }

        impl<M: Model> FilteredBy<[bool; 1], ByPresence> for $cursor<M> {
            fn asked([any]: [bool; 1]) -> Asked {
                Asked(Starts::Values(vec![value_text(any)]))
            }
        }
    )*};
}
filtered_by_relation!(OnRelatedFilter, OnManyToManyFilter);
