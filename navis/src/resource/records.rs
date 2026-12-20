//! A resource's records as its tables read them: by queries of its model.

use laravel::stream::BoxStream;

use super::*;
use crate::table::list::{Neighbours, Page, TabLink};

/// The records of `base` the user of `request` sees, as the resource's tables read them.
pub(super) struct Records<'a, R: Queries + Access + Writes + Relating> {
    pub(super) handle: &'a Handle<R>,
    pub(super) request: &'a Request,
    pub(super) base: Builder<R::Model>,
    /// A card's one record: the first row of the list, with no tabs.
    pub(super) one: bool,
}

impl<R: Queries + Access + Writes + Relating> Records<'_, R> {
    /// The resource's relations, as a query of its records needs them.
    fn parent(&self) -> (&Info, &[RelationSpec]) {
        (&self.handle.info, self.handle.relations.as_slice())
    }

    /// The records before and after `key` in the list of `state`, as a record's page walks them.
    pub(super) async fn neighbours(
        &self,
        shape: &Shape<'_, R::Model>,
        state: &ListState,
        key: &str,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<Neighbours> {
        let related = relation_query::<R::Model>(self.request, shape, state, self.parent(), false, cx).await?;
        let scoped = R::scoped_from(self.request, self.base.clone()).await?;
        let scoped = shape.in_tab(scoped, state, self.request).await?;
        list::neighbours(scoped, shape, state, related, cx, key).await
    }
}

impl<R: Queries + Access + Writes + Relating> Reads for Records<'_, R> {
    type Row = R::Model;

    async fn page(
        &self,
        shape: &Shape<'_, R::Model>,
        state: &ListState,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<(Page<R::Model>, Vec<TabLink>)> {
        let request = self.request;
        let related = relation_query::<R::Model>(request, shape, state, self.parent(), true, cx).await?;
        let scoped = R::scoped_from(request, self.base.clone()).await?;
        if self.one {
            return Ok((list::first(scoped, shape, state, related).await?, Vec::new()));
        }
        let found = list::query(scoped.clone(), shape, state, &related, cx);
        let read = async {
            let scoped = shape.in_tab(scoped, state, request).await?;
            let page = list::load(scoped, shape, state, related, cx).await?;
            let tabs = shape.tab_links(&found, page.total, state, request, cx).await?;
            Ok((page, tabs))
        };
        match read.await {
            Ok(read) => Ok(read),
            Err(error) => Err(shape.blame_tab(error, &found, request).await),
        }
    }

    async fn chunks(
        &self,
        shape: &Shape<'_, R::Model>,
        state: &ListState,
        keys: Option<&[String]>,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<BoxStream<'static, laravel::Result<Vec<R::Model>>>> {
        let request = self.request;
        let related = relation_query::<R::Model>(request, shape, state, self.parent(), false, cx).await?;
        let scoped = R::scoped_from(request, self.base.clone()).await?;
        let mut scoped = shape.in_tab(scoped, state, request).await?;
        if let Some(keys) = keys {
            let keys: Vec<_> = keys.iter().filter_map(|key| R::parse_key(key)).collect();
            scoped = scoped.filter(list::key_column::<R::Model>().is_in(keys));
        }
        let query = related.loaded(list::query(scoped, shape, state, &related, cx));
        let (name, direction) = shape.order(state);
        let query = shape.by_group(query, state, related.sort.as_ref());
        // In groups the rows aren't in the order of one column, after whose value a chunk starts.
        let sort = related.sort.or_else(|| {
            let own = || laravel::db::col(format!("{}.{name}", <R::Model as Model>::META.table));
            shape.group(state).map(|_| own())
        });
        Ok(list::in_chunks(
            query,
            (name.to_owned(), direction),
            sort,
            export::CHUNK,
        ))
    }
}
