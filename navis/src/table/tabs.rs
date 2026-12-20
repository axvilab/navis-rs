//! Tabs over a list: conditions with a name, one of them open. A tab narrows what the list shows
//! and never adds to it: its condition is one more beside the resource's `fn query`, the related
//! list's relation, the search and the filters.

use laravel::axum::http::request::Parts;
use laravel::time::civil::Date;

use super::filter::Starts;
use super::list::ListState;
use super::*;
use crate::action::slug_of;
use crate::page::{ErasedPage, KeptParts};
use crate::state::{Extract, InListScreen, extract};
use crate::user::UserType;

type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What [`Table::tab_using`] takes: an async closure returning the tab's condition, whose
/// arguments are extractors, extracted in the list's state `S`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't work out a tab's condition in `{S}`",
    label = "not a tab's condition",
    note = "`tab_using` takes an async closure returning `navis::Result` of a condition on the model's columns, such as \
            `async |cx: PageContext<User>| Ok(Order::seller_id.eq(cx.user().id))`, whose arguments are extractors, \
            such as `PageContext<User>` or `Inject<Stats>`; a list is about no record, so `RecordContext` and `Parent` \
            don't fit"
)]
pub trait TabHandler<S, Args>: Send + Sync + Sized + 'static {
    /// The types of user its contexts are written for.
    fn users() -> Vec<UserType>;

    /// Extracts the arguments and works the condition out.
    fn call(self: Arc<Self>, parts: Parts) -> Boxed<laravel::Result<Condition>>;
}

/// `TabHandler` for closures of so many extractors, as the framework's own `Handler` is written
/// for each number of arguments.
macro_rules! tab_handler {
    ($($kind:ident $name:ident),*) => {
        impl<F, Fut, S, $($kind,)*> TabHandler<S, ($($kind,)*)> for F
        where
            F: Fn($($kind),*) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Condition>> + Send + 'static,
            S: 'static,
            $($kind: Extract<S> + 'static,)*
        {
            fn users() -> Vec<UserType> {
                let users: &[Option<UserType>] = &[$(<$kind as Extract<S>>::user()),*];
                users.iter().flatten().copied().collect()
            }

            #[allow(unused_mut, unused_variables, reason = "a closure of no arguments extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts) -> Boxed<laravel::Result<Condition>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind, S>(&mut parts).await?;)*
                    (*self)($($name),*).await
                })
            }
        }
    };
}

tab_handler!();
tab_handler!(A1 a1);
tab_handler!(A1 a1, A2 a2);
tab_handler!(A1 a1, A2 a2, A3 a3);
tab_handler!(A1 a1, A2 a2, A3 a3, A4 a4);
tab_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5);
tab_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6);
tab_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7);
tab_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8);

/// Which rows a tab keeps: always the same ones, or worked out on each visit.
#[derive(Clone)]
enum Keeps {
    Fixed(Box<Condition>),
    /// What a [`TableData`](crate::TableData)'s tab keeps, as its data understands it.
    Narrow(super::Narrow),
    Live(Arc<dyn Fn(Parts) -> Boxed<laravel::Result<Condition>> + Send + Sync>),
}

/// A tab over a table's list.
#[derive(Clone)]
pub(crate) struct TabSpec {
    /// Its words in English, which the panel translates.
    pub label: String,
    /// What the address calls it: `?tab=unpaid`.
    pub slug: String,
    keeps: Keeps,
    /// The types of user its handler's contexts are written for, which the panel checks at start.
    pub users: Vec<UserType>,
}

impl TabSpec {
    /// The condition a row must meet to be in the tab, for the user of `request`.
    pub(crate) async fn condition(&self, request: &Request) -> laravel::Result<Condition> {
        let live = match &self.keeps {
            Keeps::Fixed(condition) => return Ok((**condition).clone()),
            Keeps::Live(live) => live,
            Keeps::Narrow(_) => {
                return Err(laravel::Error::msg(
                    "Navis: a tab of a table of `TableData` keeps no condition",
                ));
            }
        };
        let Some(KeptParts(parts)) = request.extension::<KeptParts>() else {
            return Err(laravel::Error::msg(
                "Navis: a list with tabs is drawn only from the panel's routes",
            ));
        };
        let mut parts = parts.clone();
        parts.extensions.insert(ErasedPage::current(request)?);
        live(parts).await
    }
}

impl TabSpec {
    /// What the tab of a [`TableData`](crate::TableData) keeps, when it is an `N`.
    pub(crate) fn narrow<N: 'static>(&self) -> Option<&N> {
        match &self.keeps {
            Keeps::Narrow(narrow) => narrow.downcast_ref(),
            _ => None,
        }
    }
}

/// `names` for a message that says what there is: "its tabs are `paid`, `unpaid`".
fn those<'a>(what: &str, names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<String> = names.map(|name| format!("`{name}`")).collect();
    match names.is_empty() {
        true => format!("{what} are none"),
        false => format!("{what} are {}", names.join(", ")),
    }
}

/// The built-in tab of every record, which comes first.
pub(crate) const ALL: &str = "All";

impl<M: TableRow> TableSpec<M> {
    #[track_caller]
    fn add_tab(&mut self, label: String, keeps: Keeps, users: Vec<UserType>) {
        assert!(
            label.chars().any(|ch| ch.is_ascii_alphanumeric()),
            "Navis: the table of `{}` has a tab `{label}` with no Latin letters, which its address is made of; name it in English and translate it with `Panel::translations`",
            M::NAME
        );
        self.tabs.push(TabSpec {
            slug: slug_of(&label),
            label,
            keeps,
            users,
        });
    }

    /// The tab the address calls `slug`.
    pub(crate) fn tab(&self, slug: &str) -> Option<&TabSpec> {
        self.tabs.iter().find(|tab| tab.slug == slug)
    }

    /// What the list opens with on the day `today`, where its address says nothing: the first tab,
    /// when there is no "All", and the filters that start set.
    pub(crate) fn opens_with(&self, today: Date) -> ListState {
        ListState {
            tab: self
                .tabs
                .first()
                .filter(|_| !self.all_tab)
                .map(|first| first.slug.clone()),
            filters: self
                .filters
                .iter()
                .filter_map(|filter| Some((filter.name.to_owned(), filter.opens_with(today)?)))
                .collect(),
            ..ListState::default()
        }
    }

    /// The list as it opens on the day `today`, then with the tab `tab` open and each of `filters`,
    /// by its name, set to its values; or what the table doesn't have.
    pub(crate) fn narrowed(
        &self,
        tab: Option<&str>,
        filters: &[(&'static str, Starts)],
        today: Date,
    ) -> Result<ListState, String> {
        let mut state = self.opens_with(today);
        if let Some(asked) = tab {
            state.tab = match self.tab(asked) {
                Some(tab) => Some(tab.slug.clone()),
                None if self.all_tab && !self.tabs.is_empty() && asked == slug_of(ALL) => None,
                None => {
                    let tabs = self.tabs.iter().map(|tab| tab.slug.as_str());
                    return Err(format!("has no tab `{asked}`; {}", those("its tabs", tabs)));
                }
            };
            state.written_out = true;
        }
        for (name, values) in filters {
            let Some(filter) = self.filters.iter().find(|filter| filter.name == *name) else {
                let names = self.filters.iter().map(|filter| filter.name);
                return Err(format!("has no filter `{name}`; {}", those("its filters", names)));
            };
            if matches!(values, Starts::Values(_)) && filter.asks_for_range() {
                return Err(format!(
                    "asks for a range in its filter `{name}`, such as `from..=to` or `from..`"
                ));
            }
            let text = filter
                .set_to(values, today)
                .ok_or_else(|| format!("can't set its filter `{name}` to these values"))?;
            state.filters.retain(|(set, _)| set != name);
            state.filters.push(((*name).to_owned(), text));
        }
        Ok(state)
    }

    /// Whether the list opens as its user left it, where the panel says `panel`: `None` where no
    /// list can.
    pub(crate) fn remembers(&self, panel: Option<bool>) -> bool {
        panel.is_some_and(|panel| self.remember.unwrap_or(panel))
    }

    /// Whether the list may open with less than every record.
    pub(crate) fn opens_narrowed(&self) -> bool {
        !self.all_tab || self.filters.iter().any(|filter| filter.starts.is_some())
    }

    /// Stops at start when the address couldn't tell two tabs apart, or none is there to open.
    pub(super) fn check_tabs(&self) {
        let model = M::NAME;
        assert!(
            self.all_tab || !self.tabs.is_empty(),
            "Navis: the table of `{model}` is `.without_all_tab()` but has no tab; add one with `.tab(..)`"
        );
        let all = (self.all_tab && !self.tabs.is_empty()).then(|| slug_of(ALL));
        let mut taken: Vec<String> = all.into_iter().collect();
        for tab in &self.tabs {
            assert!(
                !taken.contains(&tab.slug),
                "Navis: the table of `{model}` has two tabs with the address `{}`; give one another name{}",
                tab.slug,
                if self.all_tab && tab.slug == slug_of(ALL) {
                    ", or leave the built-in one out with `.without_all_tab()`"
                } else {
                    ""
                }
            );
            taken.push(tab.slug.clone());
        }
    }
}

impl<M: TableOf, C: Cursor> Table<M, C> {
    /// A tab over the list: a condition with a name, for the records people look for most. "All"
    /// comes first by itself ([`without_all_tab`](Self::without_all_tab)), then the tabs in the
    /// order they are added. Each says how many records it holds under the search and the filters
    /// set, with one more query for all of them; a table [`without_count`](Self::without_count)
    /// shows no numbers. The open one is in the address, by its name in English: `?tab=unpaid`.
    ///
    /// ```ignore
    /// table
    ///     .tab("Unpaid", Order::status.eq(OrderStatus::Placed))
    ///     .tab("Large", Order::total_cents.ge(100_000))
    /// ```
    ///
    /// A tab narrows what the user sees and is no limit: who sees what is the resource's
    /// `fn query`. Its name is in English and shows in the user's language, as the application's
    /// translations have it. The compiler can't tell a condition of another model's columns: the
    /// list then fails on its first visit and names the tab.
    ///
    /// A table of [`TableData`](crate::TableData) keeps what its `Narrow` is, which
    /// [`TableAsk::tab`](crate::TableAsk::tab) gives back: `.tab("Errors", Kept::Errors)`.
    ///
    /// # Panics
    ///
    /// At start, when the name has no Latin letters or digits, or two tabs have one address.
    #[must_use]
    #[track_caller]
    pub fn tab(mut self, label: impl Into<String>, condition: impl Into<M::Narrow>) -> Table<M, C::Settled>
    where
        M: CanTab,
    {
        let kept: Box<dyn Any + Send + Sync> = Box::new(condition.into());
        let keeps = match kept.downcast::<Condition>() {
            Ok(condition) => Keeps::Fixed(condition),
            Err(narrow) => Keeps::Narrow(Arc::from(narrow)),
        };
        self.spec.add_tab(label.into(), keeps, Vec::new());
        Table::at(self.spec)
    }

    /// Leaves out "All", the tab of every record: the list opens with its first tab.
    ///
    /// # Panics
    ///
    /// At start, when the table has no tab.
    #[must_use]
    pub fn without_all_tab(self) -> Table<M, C::Settled>
    where
        M: CanTab,
    {
        self.setting(|table| table.all_tab = false)
    }
}

impl<M: Model, C: Cursor> Table<M, C> {
    /// A [`tab`](Self::tab) whose condition needs the user, the time or something else of the
    /// visit: a handler, whose arguments are extractors.
    ///
    /// ```ignore
    /// table.tab_using("Mine", async |cx: PageContext<User>| Ok(Order::seller_id.eq(cx.user().id)))
    /// ```
    ///
    /// # Panics
    ///
    /// As [`tab`](Self::tab), and when a context names another type of user than the panel's.
    #[must_use]
    #[track_caller]
    pub fn tab_using<F: TabHandler<InListScreen<M>, Args>, Args>(
        mut self,
        label: impl Into<String>,
        condition: F,
    ) -> Table<M, C::Settled> {
        let condition = Arc::new(condition);
        let live = Keeps::Live(Arc::new(move |parts| condition.clone().call(parts)));
        self.spec.add_tab(label.into(), live, F::users());
        Table::at(self.spec)
    }
}

#[cfg(test)]
mod tests {
    use laravel::model::model;

    use super::*;

    #[model]
    pub struct Order {
        pub id: i64,
        pub tab: String,
    }

    fn checked(define: impl FnOnce(Table<Order>) -> TableSpec<Order>) -> TableSpec<Order> {
        define(Table::generated(Vec::new())).checked()
    }

    #[test]
    fn the_address_names_a_tab_in_english() {
        let table = checked(|table| {
            table
                .tab("Not paid yet!", Order::id.gt(1))
                .tab("Paid", Order::id.gt(2))
                .finished()
        });
        assert_eq!(
            table.tab("not-paid-yet").map(|tab| tab.label.as_str()),
            Some("Not paid yet!")
        );
        assert!(table.tab("all").is_none());
        assert_eq!(table.opens_with(Date::default()), ListState::default());
        let table = checked(|table| table.tab("All", Order::id.gt(1)).without_all_tab().finished());
        assert_eq!(table.opens_with(Date::default()).tab.as_deref(), Some("all"));
    }

    #[test]
    #[should_panic(expected = "has two tabs with the address `in-stock`; give one another name")]
    fn two_tabs_of_one_address_stop_the_start() {
        checked(|table| {
            table
                .tab("In stock", Order::id.gt(1))
                .tab("In stock!", Order::id.gt(2))
                .finished()
        });
    }

    #[test]
    #[should_panic(expected = "two tabs with the address `all`; give one another name, or leave the built-in one out")]
    fn a_second_all_stops_the_start() {
        checked(|table| table.tab("All", Order::id.gt(1)).finished());
    }

    #[test]
    #[should_panic(expected = "is `.without_all_tab()` but has no tab")]
    fn no_tab_to_open_stops_the_start() {
        checked(|table| table.without_all_tab().finished());
    }

    #[test]
    #[should_panic(expected = "has a tab `Мої` with no Latin letters")]
    fn a_tab_without_an_address_stops_the_start() {
        checked(|table| table.tab("Мої", Order::id.gt(1)).finished());
    }

    #[test]
    #[should_panic(expected = "filters by `tab`, a name the table's address keeps for itself")]
    fn a_filter_named_as_the_addresses_tab_stops_the_start() {
        checked(|table| table.filter(Order::tab).finished());
    }
}
