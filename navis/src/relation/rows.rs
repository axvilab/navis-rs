//! A has-many the parent's form writes, named in `rows(lines)`: what the attribute says of it, and
//! how one of its rows becomes a record or changes one.

use laravel::model::{CreateBuilder, HasMany, Replica, UpdateBuilder};
use laravel::validation::{Sometimes, Validate};

use super::*;
use crate::form::RowFields;
use crate::form::probe::{self, Field};
use crate::form::upload::Written;
use crate::resource::Record;

/// The rows of a has-many in an input struct: `Vec<StoreLine>`, or an `Option` or a `Sometimes` of
/// it, which a request may leave out.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`rows(..)` takes the rows from a field of the input struct that is a `Vec` of a struct, not `{Self}`",
    label = "not a list of rows"
)]
pub trait RowList: Default {
    type Row;
    fn take_rows(&mut self) -> Vec<Self::Row>;
}

impl<L> RowList for Vec<L> {
    type Row = L;
    fn take_rows(&mut self) -> Vec<L> {
        std::mem::take(self)
    }
}

impl<L> RowList for Option<Vec<L>> {
    type Row = L;
    fn take_rows(&mut self) -> Vec<L> {
        self.take().unwrap_or_default()
    }
}

impl<L> RowList for Sometimes<Vec<L>> {
    type Row = L;
    fn take_rows(&mut self) -> Vec<L> {
        match std::mem::take(self) {
            Self::Present(rows) => rows,
            Self::Missing => Vec::new(),
        }
    }
}

/// What the panel knows of the rows of a has-many its parent's form writes.
#[derive(Clone)]
pub(crate) struct Rows {
    /// The struct of one row, by type name, and its fields.
    pub input: &'static str,
    pub fields: Vec<Field>,
    /// The related model, and the relations its own resource names, which a row's pickers need:
    /// none until the parent's resource is built, as a plugin may bring that resource.
    pub model: TypeId,
    pub relations: Vec<RelationSpec>,
    /// The row's field that holds its record's key.
    pub key: &'static str,
    /// The column that keeps the order of the rows.
    pub position: Option<&'static str>,
    /// The most rows the form for a new record and the form for a record take, when the input
    /// struct's `max_items` says.
    pub most: (Option<usize>, Option<usize>),
    /// The form of a row when the resource's form doesn't say.
    pub form: fn(&'static str, &Rows, &RowsParent) -> Arc<dyn RowFields>,
}

/// The resource's model a row's records belong to: its name and type, and the records' relation
/// back to it, when they have two and the attribute says which.
pub(crate) struct RowsParent {
    pub name: &'static str,
    pub model: TypeId,
    pub by: Option<TypeId>,
}

impl std::fmt::Debug for Rows {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Rows").field("input", &self.input).finish()
    }
}

/// One row as its struct, its type forgotten.
pub(crate) type AnyRow = Box<dyn Any + Send>;

/// Writes the rows of a has-many of the model `M`.
pub(crate) trait WritesRows<M>: Send + Sync {
    /// The key `row` says its record has.
    fn key(&self, row: &AnyRow) -> laravel::Result<Option<String>>;
    /// Creates a record of `parent` from `row`.
    fn create(&self, parent: &M, row: AnyRow, position: Option<i64>) -> Pending<()>;
    /// Changes `line`, read just now: its columns `changed` as `row` has them and its position.
    /// Every other column keeps its value, whatever the struct made of it.
    fn update(&self, line: Record, row: AnyRow, changed: Vec<&'static str>, position: Option<i64>) -> Pending<()>;
}

/// A has-many to `N` whose rows are read as the struct `L`.
pub struct RowsDeclaration<M, N: Model, L> {
    relation: ModelDeclaration<M, N>,
    rows: Rows,
    writer: RowsOf<M, N, L>,
}

/// The model's own method of the relation.
type Method<M, N> = dyn Fn(&M) -> Builder<N> + Send + Sync;

/// Gives a new record, and one there already, its place.
type PlaceNew<N> = dyn Fn(CreateBuilder<N>, i64) -> laravel::Result<CreateBuilder<N>> + Send + Sync;
pub(crate) type PlaceOld<N> =
    dyn for<'a> Fn(UpdateBuilder<'a, N>, i64) -> laravel::Result<UpdateBuilder<'a, N>> + Send + Sync;

struct RowsOf<M, N: Model, L> {
    method: Arc<Method<M, N>>,
    key: fn(&L) -> &Option<N::Key>,
    replicate: for<'a> fn(&'a N) -> Replica<'a, N>,
    position: Option<Arc<Position<N>>>,
}

/// Sets the column that keeps the order of the rows.
struct Position<N: Model> {
    create: Box<PlaceNew<N>>,
    update: Box<PlaceOld<N>>,
}

impl<M: Model, N: Model + std::fmt::Debug> ModelDeclaration<M, N> {
    /// The form writes the relation's records, from the field `take` gives of the input struct:
    /// `many` is the model's field, `key` the row's field of its key, with its name, `replicate`
    /// the related model's own.
    #[must_use]
    pub fn rows<I, V>(
        self,
        method: impl Fn(&M) -> Builder<N> + Send + Sync + 'static,
        _many: fn(&M) -> &HasMany<N>,
        _take: fn(&mut I) -> &mut V,
        key_name: &'static str,
        key: fn(&V::Row) -> &Option<N::Key>,
        replicate: for<'a> fn(&'a N) -> Replica<'a, N>,
    ) -> RowsDeclaration<M, N, V::Row>
    where
        I: Validate,
        V: RowList,
        V::Row: Fill<N> + serde::de::DeserializeOwned + Send + 'static,
    {
        let most = max_items(&format!("{:?}", I::declared_rules()), self.name);
        RowsDeclaration {
            rows: Rows {
                input: std::any::type_name::<V::Row>(),
                fields: probe::fields::<V::Row>(),
                model: TypeId::of::<N>(),
                relations: Vec::new(),
                key: key_name,
                position: None,
                most: (most, most),
                form: crate::form::own_row::<N>,
            },
            relation: self,
            writer: RowsOf {
                method: Arc::new(method),
                key,
                replicate,
                position: None,
            },
        }
    }
}

impl<M: Model, N: Model, L: Fill<N> + Send + 'static> RowsDeclaration<M, N, L> {
    /// The form for a record saves through a struct of its own, whose rows are the same struct.
    #[must_use]
    pub fn updated<I: Validate, V: RowList<Row = L>>(mut self, _take: fn(&mut I) -> &mut V) -> Self {
        self.rows.most.1 = max_items(&format!("{:?}", I::declared_rules()), self.relation.name);
        self
    }

    /// The column that keeps the order of the rows, for `rows(lines(position = Line::position))`.
    #[must_use]
    pub fn position<T>(mut self, column: Column<N, T>) -> Self
    where
        T: TryFrom<i64> + laravel::db::IntoExpr + Clone + Send + Sync + 'static,
    {
        let name = column.name();
        let value = move |position: i64| {
            T::try_from(position)
                .map_err(|_| laravel::Error::msg(format!("Navis: `{name}` can't hold the position {position}")))
        };
        self.rows.position = Some(name);
        self.writer.position = Some(Arc::new(Position {
            create: Box::new(move |create, position| Ok(create.set(column, value(position)?))),
            update: Box::new(move |update, position| Ok(update.set(column, value(position)?))),
        }));
        self
    }

    /// The relation as the panel keeps it.
    ///
    /// # Panics
    ///
    /// As [`ModelDeclaration::spec`].
    #[must_use]
    pub fn spec(self) -> RelationSpec {
        let writer: Arc<dyn WritesRows<M>> = Arc::new(self.writer);
        RelationSpec {
            rows: Some(Arc::new(self.rows)),
            writer: Some(Arc::new(writer) as Arc<dyn Any + Send + Sync>),
            ..self.relation.spec()
        }
    }
}

impl RelationSpec {
    /// How a form of the model `M` writes the relation's records, when it does.
    pub(crate) fn writer<M: Model>(&self) -> Option<&Arc<dyn WritesRows<M>>> {
        self.writer.as_ref()?.downcast_ref::<Arc<dyn WritesRows<M>>>()
    }
}

/// A row or a line of another type than the relation's, which the attribute rules out.
fn of_other_type() -> laravel::Error {
    laravel::Error::msg("Navis: a row isn't of the struct its relation is written from")
}

impl<M: Model, N: Model, L: Fill<N> + Send + 'static> WritesRows<M> for RowsOf<M, N, L> {
    fn key(&self, row: &AnyRow) -> laravel::Result<Option<String>> {
        let row = row.downcast_ref::<L>().ok_or_else(of_other_type)?;
        Ok((self.key)(row).as_ref().map(ToString::to_string))
    }

    fn create(&self, parent: &M, row: AnyRow, position: Option<i64>) -> Pending<()> {
        // Created through the relation, whose own key wins over anything the row says.
        let create: CreateBuilder<N> = (self.method)(parent).create().into();
        let column = self.position.clone();
        Box::pin(async move {
            let row = row.downcast::<L>().map_err(|_| of_other_type())?;
            let mut create = create.fill(*row);
            if let Some((column, position)) = column.zip(position) {
                create = (column.create)(create, position)?;
            }
            create.await.map(|_| ())
        })
    }

    fn update(&self, line: Record, row: AnyRow, changed: Vec<&'static str>, position: Option<i64>) -> Pending<()> {
        let (column, replicate) = (self.position.clone(), self.replicate);
        Box::pin(async move {
            let mut line = *line.downcast::<N>().map_err(|_| of_other_type())?;
            let row = row.downcast::<L>().map_err(|_| of_other_type())?;
            let own = line.clone();
            let mut update = UpdateBuilder::new(&mut line);
            if !changed.is_empty() {
                update = update.fill(*row).fill(replicate(&own).except(Written::of(changed)));
            }
            if let Some((column, position)) = column.zip(position) {
                update = (column.update)(update, position)?;
            }
            update.await
        })
    }
}

/// The `max_items` of the field `field` in an input struct's rules. The framework gives no way to
/// read a rule, so it is taken from how the rules write themselves, `written`; without it the form
/// doesn't say how many rows fit, and the rule itself still holds.
fn max_items(written: &str, field: &str) -> Option<usize> {
    let (_, own) = written.split_once(&format!("\"{field}\": Definition {{ rules: ["))?;
    let own = &own[..own.find("], nullable: ")?];
    let (_, most) = own.split_once("MaxItems(")?;
    most.split(')').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::max_items;
    use laravel::validation::Validate;

    #[laravel::input]
    #[validate(anyone)]
    struct StoreOrder {
        #[validate(max_items(3))]
        tags: Vec<String>,
        #[validate(required, max_items(100))]
        lines: Vec<i64>,
        #[validate(required)]
        notes: Vec<i64>,
    }

    #[test]
    fn the_most_rows_are_read_from_the_rules() {
        let written = format!("{:?}", StoreOrder::declared_rules());
        assert_eq!(max_items(&written, "tags"), Some(3));
        assert_eq!(max_items(&written, "lines"), Some(100));
        assert_eq!(max_items(&written, "notes"), None);
        assert_eq!(max_items(&written, "other"), None);
    }
}
