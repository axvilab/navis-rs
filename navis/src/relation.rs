//! The relations a resource names in its attribute, `relations(author, comments)` and
//! `sync(tags)`, and what the panel reads from each: its kind, the model it leads to, and the
//! relation back from there.
//!
//! The attribute writes the model's own method for each name, `<Post>::author`, so a name that
//! isn't a relation of the model doesn't compile. The kind comes from what the method returns: a
//! query of one model is a belongs-to when it sets a column of this model (the model's `META`
//! says which), and a relation owned by this record otherwise (has-one, has-many, morph-one,
//! morph-many, or through); a `ManyToMany` is a many-to-many of any of its three kinds; a
//! morph-to returns a query whose related type is a `#[morph]` enum.
//!
//! A has-one-through or has-many-through returns the same query of one model as a has-one or a
//! has-many, so nothing the model shows tells them apart: the attribute says it, with the
//! relation the model's own declaration goes through first, `lines(through = Customer::orders)`.
//! Such a relation only reads: its records are made and changed through the relations it goes
//! through.

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use laravel::db::{Builder, Condition};
use laravel::model::{
    Column, Fill, IntoHas, IntoKeys, JoinItem, JoinRow, JoinValues, ManyToMany, Model, Morph, MorphType,
};

use crate::resource::{self, AnyResource, Info};
use crate::table::{ByJoin, ByQuery};

pub mod cursor;
mod rows;

pub use self::rows::RowList;
pub(crate) use self::rows::{AnyRow, Rows, RowsParent, WritesRows};

use self::cursor::{
    Cursor, HasManyListCursor, LinksThrough, ListCursor, ManyToManyListCursor, NoItem, OnCard, OnList,
    OnManyToManyList, OpensRecords,
};

/// The types a value is about, without holding any of them.
type Of<T> = PhantomData<fn() -> T>;

/// A relation of a resource's model, as the panel knows it.
#[derive(Clone, Debug)]
pub struct RelationSpec {
    /// The relation's name, the model's field and method.
    pub(crate) name: &'static str,
    /// The type of the model's method, which finds the relation again from `Post::author`.
    pub(crate) method: TypeId,
    pub(crate) kind: RelationKind,
    pub(crate) related: Related,
    /// How a form reads and writes the links of a many-to-many named in `sync(..)`: a
    /// [`Linker`] of the parent's model.
    pub(crate) linker: Option<Arc<dyn Any + Send + Sync>>,
    /// The related records of a parent, as the relation's own query: a [`RelatedQuery`] of the
    /// parent's model, for the relations a related list shows.
    pub(crate) query: Option<Arc<dyn Any + Send + Sync>>,
    /// How a related list links and unlinks a many-to-many's records: a [`Linking`] of the
    /// parent's model.
    pub(crate) links: Option<Arc<dyn Any + Send + Sync>>,
    /// The related records of a parent, or all the others, as a related list attaches and
    /// detaches them: a [`Narrows`] of the parent's model, for a relation of one model.
    pub(crate) narrows: Option<Arc<dyn Any + Send + Sync>>,
    /// What a record's page shows a many-to-many as when the table has no column of it: a
    /// [`ManyMaker`](crate::table::ManyMaker) of the parent's model, the related records' titles.
    pub(crate) titles: Option<Arc<dyn Any + Send + Sync>>,
    /// For a has-many in `rows(..)`: its rows, as its parent's form writes them.
    pub(crate) rows: Option<Arc<Rows>>,
    /// What writes them: see [`RelationSpec::writer`].
    pub(crate) writer: Option<Arc<dyn Any + Send + Sync>>,
}

/// The related records of a parent of the model `M`: the relation's own query of the related
/// model, boxed, which the related resource reads as its own model's query.
pub(crate) type RelatedQuery<M> = Arc<dyn Fn(&M) -> Box<dyn Any + Send> + Send + Sync>;

/// Work on the database that ends with a `T`.
pub(crate) type Pending<T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send>>;

/// The keys of the records linked to a parent of the model `M` that meet a condition.
type Linked<M> = Arc<dyn Fn(&M, Condition) -> Pending<Vec<String>> + Send + Sync>;

/// Links a parent of the model `M` to exactly the records of these keys.
type Syncs<M> = Arc<dyn Fn(&M, Vec<String>) -> Pending<()> + Send + Sync>;

/// How the panel reads and writes the links of a many-to-many of the model `M` that a form
/// writes, with the related records' keys as a form sends them.
pub(crate) struct Linker<M> {
    pub linked: Linked<M>,
    /// A text that can't be a key links nothing.
    pub sync: Syncs<M>,
}

/// The keys of a parent of the model `M`'s related records, as a form or an address sends them,
/// and the work done with them.
pub(crate) type WithKeys<M, T> = Arc<dyn Fn(&M, Vec<String>) -> Pending<T> + Send + Sync>;

/// Changes the join row of a parent of the model `M` and one of its related records, by key, with
/// the join row's values, boxed.
pub(crate) type UpdateJoin<M> = Arc<dyn Fn(&M, String, Box<dyn Any + Send>) -> Pending<u64> + Send + Sync>;

/// The related records, narrowed to those of a parent of the model `M` (`true`) or to the others.
pub(crate) type Narrows<M> = Arc<dyn Fn(&M, bool) -> crate::form::Narrowing + Send + Sync>;

/// The [`Narrows`] of the relation whose own query `records` gives.
fn narrows<M, N: Model>(records: impl Fn(&M) -> Builder<N> + Send + Sync + 'static) -> Narrows<M> {
    Arc::new(move |parent: &M, linked: bool| {
        let meta = N::META;
        let key_column = format!("{}.{}", meta.table, meta.key.name());
        let keys = records(parent).select_column(key_column.clone());
        let narrow: crate::form::Narrow<N> = Arc::new(move |query: Builder<N>| {
            let column = laravel::db::col(key_column.clone());
            query.filter(if linked {
                column.is_in(keys.clone())
            } else {
                column.is_not_in(keys.clone())
            })
        });
        crate::form::Narrowing::new(narrow)
    })
}

/// A many-to-many relation of a parent of the model `M`, as the model's method gives it.
type ManyOf<M, N, J> = Arc<dyn Fn(&M) -> ManyToMany<M, N, J> + Send + Sync>;

/// How a related list links a parent of the model `M` to records of a many-to-many and unlinks
/// them, with the related records' keys as an address sends them.
pub(crate) struct Linking<M> {
    /// Links the records, their join rows taking their defaults.
    pub attach: WithKeys<M, ()>,
    /// Unlinks the records; how many links it removed.
    pub detach: WithKeys<M, u64>,
    /// Changes the join row of the record of this key with values a [`JoinToggle`] wrote,
    /// boxed; how many rows it changed.
    pub update: UpdateJoin<M>,
    /// The join rows of the records of these keys, by key, as JSON: when the attribute names the
    /// join row.
    pub joins: Option<WithKeys<M, HashMap<String, serde_json::Value>>>,
    /// The related records, narrowed to those linked (`true`) or to the others: a
    /// [`Narrowing`](crate::form::Narrowing) of the related model.
    pub narrow: Narrows<M>,
    /// The join row's type, when the attribute names it.
    pub join: Option<TypeId>,
}

/// What a relation is, as the panel reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RelationKind {
    /// The model's own column holds the related record's key, or the column `owner` names.
    BelongsTo {
        foreign_key: &'static str,
        owner: Option<Owner>,
    },
    /// The related records are this record's: has-one, has-many, morph-one, morph-many, or a
    /// relation through others. `by` names the related model's relation back, when it has two;
    /// `through` says the attribute names it as a relation through others, which only reads.
    Owned { by: Option<TypeId>, through: bool },
    /// Records linked through a join table; `join` names the join row's table when the
    /// attribute names its type, and `synced` says a form writes the links.
    ManyToMany { join: Option<&'static str>, synced: bool },
    /// The model's own two columns hold the related record's type and key.
    MorphTo {
        type_column: &'static str,
        id_column: &'static str,
    },
}

/// The related column a belongs-to's key holds when it isn't the related key: its name, and
/// the value of its own type that a text sent by a form or an address stands for, so that
/// comparing them works on every database.
#[derive(Clone, Copy)]
pub(crate) struct Owner {
    pub name: &'static str,
    pub value: fn(&str) -> Option<laravel::db::Value<'static>>,
}

impl Owner {
    pub(crate) fn of<N, T>(column: Column<N, T>) -> Self
    where
        T: serde::de::DeserializeOwned + Into<laravel::db::Value<'static>>,
    {
        Self {
            name: column.name(),
            value: owner_value::<T>,
        }
    }
}

impl PartialEq for Owner {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for Owner {}

impl std::fmt::Debug for Owner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name)
    }
}

/// The value of type `T` that `text` stands for: a text as it is, a number or a flag as written.
pub(crate) fn from_text<T: serde::de::DeserializeOwned>(text: &str) -> Option<T> {
    serde_json::from_value::<T>(serde_json::Value::String(text.to_owned()))
        .or_else(|_| serde_json::from_str::<T>(text))
        .ok()
}

/// The value of an owner column of type `T` that `text` stands for.
fn owner_value<T: serde::de::DeserializeOwned + Into<laravel::db::Value<'static>>>(
    text: &str,
) -> Option<laravel::db::Value<'static>> {
    from_text::<T>(text).map(Into::into)
}

/// Where a relation leads.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Related {
    /// To records of one model.
    Model { model: TypeId, name: &'static str },
    /// To a record of any model of a `#[morph]` enum: `parses` says whether the enum lists the
    /// model of a morph name.
    Morph { parses: fn(&str) -> bool },
}

/// A relation method of the model `M`, before the panel knows its kind. The attribute writes
/// `(&&&Probe::<Post, _>::new(<Post>::author)).declare("author")`: which of [`ToMany`],
/// [`ToModel`] and [`ToMorph`] answers depends on what the method returns.
pub struct Probe<M, F> {
    method: F,
    model: Of<M>,
}

impl<M, F> Probe<M, F> {
    /// The probe of `method`.
    pub const fn new(method: F) -> Self {
        Self {
            method,
            model: PhantomData,
        }
    }
}

/// A relation whose method returns a `ManyToMany`.
pub trait ToMany<M: Model, N: Model, J> {
    fn declare(&self, name: &'static str) -> ManyDeclaration<M, N, J>;
}

impl<M, N, J, F> ToMany<M, N, J> for Probe<M, F>
where
    M: Model,
    N: Model,
    J: JoinItem<N>,
    N::Key: IntoKeys<N, J::Values>,
    F: Fn(&M) -> ManyToMany<M, N, J> + Copy + Send + Sync + 'static,
{
    fn declare(&self, name: &'static str) -> ManyDeclaration<M, N, J> {
        let method = self.method;
        let linked = move |parent: &M, condition: Condition| -> Pending<Vec<String>> {
            let query = method(parent).query().filter(condition);
            Box::pin(async move { Ok(query.get().await?.iter().map(crate::table::list::key_of).collect()) })
        };
        let sync = move |parent: &M, keys: Vec<String>| -> Pending<()> {
            let relation = method(parent);
            let keys: Vec<N::Key> = keys.iter().filter_map(|key| from_text(key)).collect();
            Box::pin(async move { relation.sync(keys).await.map(|_| ()) })
        };
        ManyDeclaration {
            name,
            method: TypeId::of::<F>(),
            join: None,
            synced: false,
            linker: Linker {
                linked: Arc::new(linked),
                sync: Arc::new(sync),
            },
            relation: Arc::new(method),
            joins: None,
            titles: crate::table::ManyColumn::maker(name, method, N::META.name),
            types: PhantomData,
        }
    }
}

/// A relation whose method returns a query of one model.
pub trait ToModel<M, N> {
    fn declare(&self, name: &'static str) -> ModelDeclaration<M, N>;
}

impl<M, N, F> ToModel<M, N> for &Probe<M, F>
where
    M: Model,
    N: Model,
    F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static,
{
    fn declare(&self, name: &'static str) -> ModelDeclaration<M, N> {
        let method = self.method;
        let query: RelatedQuery<M> = Arc::new(move |parent: &M| Box::new(method(parent)) as Box<dyn Any + Send>);
        ModelDeclaration {
            name,
            method: TypeId::of::<F>(),
            by: None,
            owner: None,
            through: false,
            query,
            narrows: narrows(method),
            types: PhantomData,
        }
    }
}

/// A morph-to: a relation whose related type is a `#[morph]` enum.
pub trait ToMorph<M> {
    fn declare(&self, name: &'static str) -> MorphDeclaration<M>;
}

impl<M, F> ToMorph<M> for &&Probe<M, F>
where
    M: Model,
    F: IntoHas<M> + 'static,
    F::Related: Morph,
{
    fn declare(&self, name: &'static str) -> MorphDeclaration<M> {
        MorphDeclaration {
            name,
            method: TypeId::of::<F>(),
            parses: parses::<F::Related>,
            model: PhantomData,
        }
    }
}

/// Whether the `#[morph]` enum `E` lists the model whose morph name is `name`.
fn parses<E: Morph>(name: &str) -> bool {
    MorphType::<E>::parse(name).is_some()
}

/// A relation to records of one model `N`, as the attribute declares it.
pub struct ModelDeclaration<M, N> {
    name: &'static str,
    method: TypeId,
    by: Option<TypeId>,
    owner: Option<Owner>,
    through: bool,
    query: RelatedQuery<M>,
    narrows: Narrows<M>,
    types: Of<(M, N)>,
}

impl<M: Model, N: Model> ModelDeclaration<M, N> {
    /// The related model's relation back to this one, for `comments(by = Comment::post)`.
    #[must_use]
    pub fn by<G: IntoHas<N> + 'static>(mut self, _back: G) -> Self {
        self.by = Some(TypeId::of::<G>());
        self
    }

    /// The related model's column the foreign key holds, for `author(owner = User::email)`.
    #[must_use]
    pub fn owner<T: serde::de::DeserializeOwned + Into<laravel::db::Value<'static>>>(
        mut self,
        column: Column<N, T>,
    ) -> Self {
        self.owner = Some(Owner::of(column));
        self
    }

    /// The relation goes through others, as the model declares it with
    /// `#[has_many_through(Customer::orders, Order::lines)]` or `#[has_one_through(..)]`: for
    /// `lines(through = Customer::orders)`, the model's relation it goes through first. The
    /// panel only reads its records.
    #[must_use]
    pub fn through<G: IntoHas<M> + 'static>(mut self, _first: G) -> Self {
        self.through = true;
        self
    }

    /// The relation as the panel keeps it: a belongs-to when it sets a column of `M`.
    ///
    /// # Panics
    ///
    /// When `owner` is given for a relation that isn't a belongs-to, `by` for one that is or
    /// goes through others, or `through` for a belongs-to.
    #[must_use]
    pub fn spec(self) -> RelationSpec {
        let foreign_key = M::META
            .columns
            .iter()
            .find(|column| column.relations.contains(&self.name))
            .map(|column| column.name);
        let kind = match foreign_key {
            Some(foreign_key) => {
                assert!(
                    self.by.is_none(),
                    "Navis: `{}::{}` is a belongs-to; `by` is for the relations whose records point back",
                    M::META.name,
                    self.name
                );
                assert!(
                    !self.through,
                    "Navis: `{}::{}` is a belongs-to; `through` is for a has-one-through or has-many-through",
                    M::META.name,
                    self.name
                );
                RelationKind::BelongsTo {
                    foreign_key,
                    owner: self.owner,
                }
            }
            None => {
                assert!(
                    self.owner.is_none(),
                    "Navis: `{}::{}` isn't a belongs-to; `owner` names the related column a belongs-to's key holds",
                    M::META.name,
                    self.name
                );
                assert!(
                    !(self.through && self.by.is_some()),
                    "Navis: `{}::{}` goes through others, so its records have no relation back to `{}`; drop `by`",
                    M::META.name,
                    self.name,
                    M::META.name
                );
                RelationKind::Owned {
                    by: self.by,
                    through: self.through,
                }
            }
        };
        RelationSpec {
            name: self.name,
            method: self.method,
            kind,
            related: Related::Model {
                model: TypeId::of::<N>(),
                name: N::META.name,
            },
            linker: None,
            query: Some(Arc::new(self.query) as Arc<dyn Any + Send + Sync>),
            links: None,
            narrows: Some(Arc::new(self.narrows) as Arc<dyn Any + Send + Sync>),
            titles: None,
            rows: None,
            writer: None,
        }
    }
}

/// A many-to-many relation to `N` through the join item `J`, as the attribute declares it.
pub struct ManyDeclaration<M: Model, N: Model, J> {
    name: &'static str,
    method: TypeId,
    join: Option<&'static str>,
    synced: bool,
    linker: Linker<M>,
    /// The model's own method.
    relation: ManyOf<M, N, J>,
    /// Reads the join rows, when the attribute names their type.
    joins: Option<WithKeys<M, HashMap<String, serde_json::Value>>>,
    /// The column of the related records' titles a record's page shows.
    titles: crate::table::ManyMaker<M>,
    types: Of<(M, N, J)>,
}

impl<M: Model, N: Model, J: JoinItem<N>> ManyDeclaration<M, N, J> {
    /// The relation's join row, for `sync(tags(join = PostTag))`: it must be the relation's own.
    #[must_use]
    pub fn join(mut self, _row: PhantomData<J>) -> Self
    where
        J: JoinRow + serde::Serialize,
    {
        self.join = Some(J::TABLE);
        let relation = Arc::clone(&self.relation);
        let joins = move |parent: &M, keys: Vec<String>| -> Pending<HashMap<String, serde_json::Value>> {
            let keys: Vec<N::Key> = keys.iter().filter_map(|key| from_text(key)).collect();
            let query = relation(parent)
                .joined()
                .query(move |query| query.filter(crate::table::list::key_column::<N>().is_in(keys)));
            Box::pin(async move {
                let mut rows = HashMap::new();
                for item in query.get().await? {
                    rows.insert(crate::table::list::key_of(&*item), serde_json::to_value(&item.join)?);
                }
                Ok(rows)
            })
        };
        self.joins = Some(Arc::new(joins));
        self
    }

    /// A form writes the links, for `sync(tags)`.
    #[must_use]
    pub const fn sync(mut self) -> Self {
        self.synced = true;
        self
    }

    /// The relation as the panel keeps it.
    #[must_use]
    pub fn spec(self) -> RelationSpec
    where
        N::Key: IntoKeys<N, J::Values>,
    {
        let relation = self.relation;
        let method = Arc::clone(&relation);
        let query: RelatedQuery<M> =
            Arc::new(move |parent: &M| Box::new(method(parent).query()) as Box<dyn Any + Send>);
        let links = Linking::<M> {
            attach: {
                let relation = Arc::clone(&relation);
                Arc::new(move |parent: &M, keys: Vec<String>| -> Pending<()> {
                    let keys: Vec<N::Key> = keys.iter().filter_map(|key| from_text(key)).collect();
                    let attached = relation(parent).attach(keys);
                    Box::pin(attached)
                })
            },
            detach: {
                let relation = Arc::clone(&relation);
                Arc::new(move |parent: &M, keys: Vec<String>| -> Pending<u64> {
                    let keys: Vec<N::Key> = keys.iter().filter_map(|key| from_text(key)).collect();
                    let detached = relation(parent).detach(keys);
                    Box::pin(detached)
                })
            },
            update: {
                let relation = Arc::clone(&relation);
                Arc::new(
                    move |parent: &M, key: String, values: Box<dyn Any + Send>| -> Pending<u64> {
                        let (Some(key), Ok(values)) = (from_text::<N::Key>(&key), values.downcast::<J::Values>())
                        else {
                            return Box::pin(async { Ok(0) });
                        };
                        let updated = relation(parent).update_join_row(key, *values);
                        Box::pin(updated)
                    },
                )
            },
            joins: self.joins,
            narrow: {
                let relation = Arc::clone(&relation);
                narrows(move |parent: &M| relation(parent).query())
            },
            join: self.join.map(|_| TypeId::of::<J>()),
        };
        RelationSpec {
            name: self.name,
            method: self.method,
            kind: RelationKind::ManyToMany {
                join: self.join,
                synced: self.synced,
            },
            related: Related::Model {
                model: TypeId::of::<N>(),
                name: N::META.name,
            },
            linker: self.synced.then(|| Arc::new(self.linker) as Arc<dyn Any + Send + Sync>),
            query: Some(Arc::new(query) as Arc<dyn Any + Send + Sync>),
            links: Some(Arc::new(links) as Arc<dyn Any + Send + Sync>),
            narrows: None,
            titles: Some(Arc::new(self.titles) as Arc<dyn Any + Send + Sync>),
            rows: None,
            writer: None,
        }
    }
}

/// A morph-to relation, as the attribute declares it.
pub struct MorphDeclaration<M> {
    name: &'static str,
    method: TypeId,
    parses: fn(&str) -> bool,
    model: PhantomData<fn() -> M>,
}

impl<M: Model> MorphDeclaration<M> {
    /// The relation as the panel keeps it, with the model's columns that hold the related
    /// record's type and key.
    ///
    /// # Panics
    ///
    /// When the model doesn't have the relation's two columns.
    #[must_use]
    pub fn spec(self) -> RelationSpec {
        let columns: Vec<&'static str> = M::META
            .columns
            .iter()
            .filter(|column| column.relations.contains(&self.name))
            .map(|column| column.name)
            .collect();
        let type_column = columns.iter().copied().find(|name| name.ends_with("_type"));
        let id_column = columns.iter().copied().find(|name| !name.ends_with("_type"));
        let (Some(type_column), Some(id_column)) = (type_column, id_column) else {
            panic!(
                "Navis: `{}::{}` is a morph-to without its type and key columns",
                M::META.name,
                self.name
            );
        };
        RelationSpec {
            name: self.name,
            method: self.method,
            kind: RelationKind::MorphTo { type_column, id_column },
            related: Related::Morph { parses: self.parses },
            linker: None,
            query: None,
            links: None,
            narrows: None,
            titles: None,
            rows: None,
            writer: None,
        }
    }
}

/// The related lists under a record's form: the records of its has-many relations, each the
/// related resource's own table narrowed to the record's, and the cards of its one related
/// records. It arrives generated, with a list for every has-many relation the resource names in
/// `relations(..)`; naming any list or card replaces that.
///
/// `C` is the item the chain is on ([`cursor`]): a list's options exist only after a list, a
/// many-to-many's only after a many-to-many's list, and a card takes only `.without_edit()` and
/// `.read_only()`.
///
/// ```ignore
/// fn relations(relations: Relations<Customer>) -> Relations<Customer> {
///     relations.list(Customer::orders).without_delete()
/// }
/// ```
pub struct Relations<M: Model, C = NoItem> {
    /// What the definition holds so far, whatever item the chain is on.
    spec: RelationsSpec<M>,
    /// The item the chain is on: a marker, nothing at run time.
    cursor: Of<C>,
}

/// What a record's cards and related lists hold. Every option's work is done here, once per
/// model; [`Relations`] only adds the cursor, so its methods stay one line each.
pub(crate) struct RelationsSpec<M: Model> {
    /// The relations the attribute names.
    relations: Vec<RelationSpec>,
    named: Vec<ListSpec>,
    /// How the lists show when there are several, unless the panel says.
    layout: Option<RelatedLayout>,
    model: Of<M>,
}

/// How a record's page shows its related lists when it has more than one. A single list always
/// shows under the form with its heading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RelatedLayout {
    /// One tab per list, each with the related resource's icon and how many records it holds;
    /// only the open tab's list is drawn, the others when opened. The open tab is in the
    /// address, so its link works without the script too.
    #[default]
    Tabs,
    /// Every list under the form, one after another, each with its heading.
    Stacked,
}

/// A related list, as the panel keeps it.
#[derive(Clone, Debug)]
pub(crate) struct ListSpec {
    /// The relation's name.
    pub relation: &'static str,
    /// The related model.
    pub related: TypeId,
    pub create: bool,
    pub edit: bool,
    pub delete: bool,
    /// The resource took editing or deleting away from the list (`without_edit`,
    /// `without_delete`, `read_only`), rather than the relation's kind not offering it: only
    /// these hold on the record's pages and dialogs opened from the list.
    pub withheld: Withheld,
    /// The resource names the list, rather than having it generated.
    pub named: bool,
    /// The records are linked through a join table: a many-to-many.
    pub linked: bool,
    /// The list attaches records the user picks, and detaches its own: a many-to-many's links them
    /// and unlinks them, a has-many's writes the column of theirs that ties them to the record.
    pub attach: bool,
    pub detach: bool,
    /// The join row's columns the list switches on and off.
    pub toggles: Vec<JoinToggle>,
    /// A card of the one related record rather than a list: a belongs-to's, or a has-one's.
    pub card: bool,
}

/// What the resource took away from a related list on purpose.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Withheld {
    pub edit: bool,
    pub delete: bool,
}

/// A boolean column of a many-to-many's join row that its related list switches in each row.
#[derive(Clone)]
pub(crate) struct JoinToggle {
    /// The column, by its name.
    pub column: &'static str,
    /// The join row's values that set it on or off, boxed as the relation's writes take them.
    pub write: Arc<dyn Fn(bool) -> Box<dyn Any + Send> + Send + Sync>,
}

impl std::fmt::Debug for JoinToggle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.column)
    }
}

/// What [`Relations::list`] takes: a has-many, a has-one or a relation through others, whose
/// method returns a query, or a many-to-many. `K` tells them apart and is never written.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a relation whose records a related list shows",
    label = "not a list's relation",
    note = "a list shows a has-many, a relation through others or a many-to-many the resource lists in `relations(..)`: `.list(Customer::orders)`"
)]
pub trait ListOf<M: Model, K> {
    /// The state of the chain once it is named.
    type Cursor: Cursor;
}

/// What [`Relations::card`] takes: a belongs-to or a has-one, whose method returns a query of
/// one model. `K` is never written.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a relation of one record a card can show",
    label = "not a card's relation",
    note = "a card shows a belongs-to or a has-one the resource lists in `relations(..)`, `.card(Order::customer)`; a many-to-many's records show in a list, `.list(Order::tags)`"
)]
pub trait CardOf<M: Model, K> {
    /// The state of the chain once it is named.
    type Cursor: Cursor;
}

// A belongs-to returns the same query as a has-many, so `list` checks the kind at start: only
// the model's `META` and the attribute tell them apart.
#[diagnostic::do_not_recommend]
impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + 'static> ListOf<M, ByQuery<N>> for F {
    type Cursor = OnList<N>;
}

#[diagnostic::do_not_recommend]
impl<M: Model, N: Model, J: 'static, F: Fn(&M) -> ManyToMany<M, N, J> + 'static> ListOf<M, ByJoin<N, J>> for F {
    type Cursor = OnManyToManyList<N, J>;
}

// A has-many returns the same query as a has-one or a belongs-to; a card of one shows its first
// record, as a has-one's.
#[diagnostic::do_not_recommend]
impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + 'static> CardOf<M, ByQuery<N>> for F {
    type Cursor = OnCard<N>;
}

impl<M: Model> Relations<M> {
    /// The lists of a resource whose attribute names `relations`.
    pub(crate) fn generated(relations: Vec<RelationSpec>) -> Self {
        Self::at(RelationsSpec {
            relations,
            named: Vec::new(),
            layout: None,
            model: PhantomData,
        })
    }
}

impl<M: Model, C> Relations<M, C> {
    conditional!();

    /// The definition `spec`, its chain on the item `C`.
    #[inline]
    const fn at(spec: RelationsSpec<M>) -> Self {
        Self {
            spec,
            cursor: PhantomData,
        }
    }

    /// The finished lists and cards, as the panel keeps them.
    pub(crate) fn finished(self) -> RelationsSpec<M> {
        self.spec
    }

    /// Shows the records of the relation under the record's form: the related resource's
    /// table, with its columns, search, sorting, filters, pages and actions, of the records of
    /// this one. A button creates one with the key that ties it to this record filled in. A
    /// many-to-many's list also links records the user picks, and unlinks its own; a record
    /// created from it is linked. The methods that follow change this list.
    ///
    /// # Panics
    ///
    /// When the relation isn't one the resource names in `relations(..)`, is a belongs-to, is a
    /// many-to-many in `sync(..)`, or is named twice.
    #[must_use]
    #[track_caller]
    pub fn list<X: ListOf<M, K> + 'static, K>(self, relation: X) -> Relations<M, X::Cursor> {
        let _ = relation;
        Relations::at(self.spec.list(TypeId::of::<X>()))
    }

    /// Shows the one record of the relation under the record's form as a card, above the lists:
    /// the values of the related resource's table that the user shows, and a link to the
    /// record's form when the related resource's policy lets the user change it. For a
    /// belongs-to, such as an order's customer, or a relation of one record, such as a
    /// customer's address. `.without_edit()` or `.read_only()` takes the link away; a list's other
    /// options don't compile after it.
    ///
    /// # Panics
    ///
    /// When the relation isn't one the resource names in `relations(..)`, or is named twice.
    #[must_use]
    #[track_caller]
    pub fn card<X: CardOf<M, K> + 'static, K>(self, relation: X) -> Relations<M, X::Cursor> {
        let _ = relation;
        Relations::at(self.spec.card(TypeId::of::<X>()))
    }

    /// The list offers no button to create a record.
    ///
    /// # Panics
    ///
    /// After a relation through others, which creates nothing.
    #[must_use]
    #[track_caller]
    pub fn without_create(mut self) -> Self
    where
        C: ListCursor,
    {
        self.spec.without_create();
        self
    }

    /// The list's rows, or the card, don't lead to their records' forms.
    #[must_use]
    pub fn without_edit(mut self) -> Self
    where
        C: OpensRecords,
    {
        let list = self.spec.last();
        list.edit = false;
        list.withheld.edit = true;
        self
    }

    /// The list offers no way to delete its records: no Delete and no action allowed as deleting
    /// is (`.permission(Permission::Delete)`), in its rows nor on the record's page, dialog and
    /// form opened from them.
    #[must_use]
    pub fn without_delete(mut self) -> Self
    where
        C: ListCursor,
    {
        let list = self.spec.last();
        list.delete = false;
        list.withheld.delete = true;
        self
    }

    /// The list only shows its records: it neither creates, changes, deletes, links nor unlinks
    /// them, nor does the record's page or dialog opened from it offer Edit or Delete. Its rows
    /// still run the related resource's own actions. On a card it takes the link to the
    /// record's form away, as `.without_edit()` does.
    #[must_use]
    pub fn read_only(mut self) -> Self
    where
        C: OpensRecords,
    {
        self.spec.read_only();
        self
    }

    /// A many-to-many's list offers no way to link records the user picks.
    #[must_use]
    pub fn without_attach(mut self) -> Self
    where
        C: ManyToManyListCursor,
    {
        self.spec.last().attach = false;
        self
    }

    /// A many-to-many's list offers no way to unlink its records.
    #[must_use]
    pub fn without_detach(mut self) -> Self
    where
        C: ManyToManyListCursor,
    {
        self.spec.last().detach = false;
        self
    }

    /// A has-many's list attaches records the user picks, as a many-to-many's does. A record has one
    /// parent, so one attached leaves the parent it had; the user is told which and asked first. It
    /// is saved as its own form would be with that one change: for who may update both records,
    /// through the related resource's input struct and `update`, and the model's hooks. Only the
    /// column that ties it to this record is written.
    ///
    /// ```ignore
    /// relations.list(Customer::orders).attachable()
    /// ```
    #[must_use]
    pub fn attachable(mut self) -> Self
    where
        C: HasManyListCursor,
    {
        self.spec.last().attach = true;
        self
    }

    /// A has-many's list detaches its records: each stays, with no parent. It is saved as
    /// [`attachable`](Self::attachable) says, so the column that ties it to this record must be an
    /// `Option` in the model and in the related resource's input struct.
    ///
    /// ```ignore
    /// relations.list(Customer::orders).attachable().detachable()
    /// ```
    #[must_use]
    pub fn detachable(mut self) -> Self
    where
        C: HasManyListCursor,
    {
        self.spec.last().detach = true;
        self
    }

    /// A many-to-many's list shows the boolean `column` of the relation's join row in each row,
    /// as a switch that turns it on and off; `write` gives the join row's values for either. The
    /// join row is the relation's own: another one doesn't compile.
    ///
    /// ```ignore
    /// relations
    ///     .list(Collection::products)
    ///     .join_toggle(Placement::featured, |featured| joined!(Placement { featured }))
    /// ```
    ///
    /// # Panics
    ///
    /// When the attribute doesn't name the relation's join row
    /// (`relations(products(join = Placement))`).
    #[must_use]
    #[track_caller]
    pub fn join_toggle<J: JoinRow, W>(mut self, column: Column<J, bool>, write: W) -> Self
    where
        C: LinksThrough<J>,
        W: Fn(bool) -> JoinValues<J> + Send + Sync + 'static,
    {
        let toggle = JoinToggle {
            column: column.name(),
            write: Arc::new(move |on| Box::new(write(on)) as Box<dyn Any + Send>),
        };
        self.spec.join_toggle(TypeId::of::<J>(), toggle);
        self
    }
}

impl<M: Model, C: Cursor> Relations<M, C> {
    /// How this resource's record pages show their related lists when there are several:
    /// [`RelatedLayout::Tabs`] unless the panel says otherwise
    /// ([`Panel::related_layout`](crate::Panel::related_layout)).
    ///
    /// ```ignore
    /// relations.list(Customer::orders).list(Customer::lines).layout(RelatedLayout::Stacked)
    /// ```
    #[must_use]
    pub fn layout(mut self, layout: RelatedLayout) -> Relations<M, C::Settled> {
        self.spec.layout = Some(layout);
        Relations::at(self.spec)
    }
}

impl<M: Model> RelationsSpec<M> {
    /// The layout this resource asks for, if any.
    pub(crate) fn layout_asked(&self) -> Option<RelatedLayout> {
        self.layout
    }

    /// The lists: those named, else one for each relation a list shows.
    pub(crate) fn lists(self) -> Vec<ListSpec> {
        if !self.named.is_empty() {
            return self.named;
        }
        self.relations
            .iter()
            .filter_map(|relation| list_of(relation, false))
            .collect()
    }

    /// The relation whose method has the type `method`, which the resource must list; `what`
    /// names the items asking, for the message.
    #[track_caller]
    fn listed(&self, method: TypeId, what: &str) -> &RelationSpec {
        let Some(spec) = RelationSpec::find(&self.relations, method) else {
            panic!(
                "Navis: the {what} of `{}` name a relation its resource doesn't list; name it in the attribute: `relations(..)`",
                M::META.name
            );
        };
        spec
    }

    /// Adds `item`, the list or card of a relation not named yet.
    #[track_caller]
    fn named(mut self, item: ListSpec) -> Self {
        assert!(
            self.named.iter().all(|named| named.relation != item.relation),
            "Navis: the related lists and cards of `{}` name `{}` twice",
            M::META.name,
            item.relation
        );
        self.named.push(item);
        self
    }

    /// Adds the list of the relation whose method has the type `method`.
    #[track_caller]
    fn list(self, method: TypeId) -> Self {
        let spec = self.listed(method, "related lists");
        // `sync(..)` is the attribute's, so only the start knows it.
        assert!(
            !matches!(spec.kind, RelationKind::ManyToMany { synced: true, .. }),
            "Navis: the related lists of `{}` name `{}`, whose links its form writes (`sync({})`); a relation's links are managed in one place: name it in `relations(..)` instead, and drop its field from the input",
            M::META.name,
            spec.name,
            spec.name
        );
        assert!(
            spec.rows.is_none(),
            "Navis: the related lists of `{}` name `{}`, whose records its form writes (`rows({})`); they are written in one place: name it in `relations(..)` instead, and drop its field from the input",
            M::META.name,
            spec.name,
            spec.name
        );
        // A belongs-to's method returns a query as a has-many's does; the model's `META` tells.
        let Some(list) = list_of(spec, true) else {
            panic!(
                "Navis: the related lists of `{}` name `{}`, a belongs-to; a list shows a has-many, a relation through others or a many-to-many, and a belongs-to's record shows as `.card({})`",
                M::META.name,
                spec.name,
                spec.name
            );
        };
        self.named(list)
    }

    /// Adds the card of the relation whose method has the type `method`.
    #[track_caller]
    fn card(self, method: TypeId) -> Self {
        let spec = self.listed(method, "cards");
        assert!(
            spec.rows.is_none(),
            "Navis: the cards of `{}` name `{}`, whose records its form writes (`rows({})`); they are written in one place",
            M::META.name,
            spec.name,
            spec.name
        );
        let Related::Model { model, .. } = spec.related else {
            panic!(
                "Navis: the cards of `{}` name `{}`, which leads to records of several models",
                M::META.name,
                spec.name
            );
        };
        let card = ListSpec {
            relation: spec.name,
            related: model,
            create: false,
            edit: true,
            delete: false,
            withheld: Withheld::default(),
            named: true,
            linked: false,
            attach: false,
            detach: false,
            toggles: Vec::new(),
            card: true,
        };
        self.named(card)
    }

    /// The list or card named last; the cursor allows a list's option only after one.
    fn last(&mut self) -> &mut ListSpec {
        let model = M::META.name;
        self.named
            .last_mut()
            .unwrap_or_else(|| panic!("Navis: the related lists of `{model}` set a list's option before naming one"))
    }

    /// The last list offers no button to create a record.
    #[track_caller]
    fn without_create(&mut self) {
        let model = M::META.name;
        let relation = self.last().relation;
        // A relation through others returns the same query as a has-many: only the attribute's
        // `through = ..` says it, so no type tells its list apart and the start does.
        let through = self
            .relations
            .iter()
            .any(|spec| spec.name == relation && matches!(spec.kind, RelationKind::Owned { through: true, .. }));
        assert!(
            !through,
            "Navis: the related lists of `{model}` say `.without_create()` after `{relation}`, which goes through others and creates nothing; leave it out"
        );
        self.last().create = false;
    }

    /// The last list or card only shows its records.
    fn read_only(&mut self) {
        let list = self.last();
        list.create = false;
        list.edit = false;
        list.delete = false;
        list.withheld = Withheld {
            edit: true,
            delete: true,
        };
        list.attach = false;
        list.detach = false;
        list.toggles.clear();
    }

    /// The last list, a many-to-many's whose join row is `join`, switches a column of it.
    #[track_caller]
    fn join_toggle(&mut self, join: TypeId, toggle: JoinToggle) {
        let model = M::META.name;
        let relation = self.last().relation;
        // The attribute's `join = ..` is what reads the join rows, so only the start knows it.
        let named = self
            .relations
            .iter()
            .find(|spec| spec.name == relation)
            .and_then(|spec| spec.links.as_ref()?.downcast_ref::<Linking<M>>()?.join);
        assert!(
            named == Some(join),
            "Navis: the related list `{relation}` of `{model}` switches `{}` of its join row, which the attribute doesn't name; name it: `relations({relation}(join = ..))`",
            toggle.column
        );
        self.last().toggles.push(toggle);
    }
}

/// The list of `relation`, when a list shows its records: a has-many's, or a many-to-many's,
/// which links and unlinks records rather than deleting them. A relation through others only
/// shows them, each leading to its own form.
fn list_of(relation: &RelationSpec, named: bool) -> Option<ListSpec> {
    let Related::Model { model, .. } = relation.related else {
        return None;
    };
    let linked = match relation.kind {
        RelationKind::Owned { through: true, .. } => {
            return Some(ListSpec {
                relation: relation.name,
                related: model,
                create: false,
                edit: true,
                delete: false,
                withheld: Withheld::default(),
                named,
                linked: false,
                attach: false,
                detach: false,
                toggles: Vec::new(),
                card: false,
            });
        }
        // A form writes its records, as it does the links of one in `sync(..)`.
        RelationKind::Owned { .. } if relation.rows.is_some() => return None,
        RelationKind::Owned { .. } => false,
        // A form writes the links of one in `sync(..)`: its own list would be a second place.
        RelationKind::ManyToMany { synced: true, .. } if !named => return None,
        RelationKind::ManyToMany { .. } => true,
        _ => return None,
    };
    Some(ListSpec {
        relation: relation.name,
        related: model,
        create: true,
        edit: true,
        delete: !linked,
        withheld: Withheld::default(),
        named,
        linked,
        attach: linked,
        detach: linked,
        toggles: Vec::new(),
        card: false,
    })
}

impl RelationSpec {
    /// Whether the related records hold this record's key themselves: not a relation through
    /// others, nor through a join table.
    pub(crate) const fn is_direct(&self) -> bool {
        matches!(self.kind, RelationKind::Owned { through: false, .. })
    }

    /// What reads and changes the links of `M`'s relation, when it is one of links.
    pub(crate) fn linker<M: Model>(&self) -> Option<&Linker<M>> {
        self.linker.as_ref()?.downcast_ref()
    }

    /// The relation of `relations` whose method has the type `method`.
    pub(crate) fn find(relations: &[Self], method: TypeId) -> Option<&Self> {
        relations.iter().find(|relation| relation.method == method)
    }
}

/// Checks every resource's relations against the others: each leads to a model with a resource,
/// and the relation back from there is clear.
///
/// # Panics
///
/// With every problem found, one a line.
pub(crate) fn check(resources: &BTreeMap<String, Arc<dyn AnyResource>>) {
    let mut problems = Vec::new();
    for resource in resources.values() {
        for relation in resource.relations() {
            if let Err(problem) = related_resources(resources, resource.info(), relation)
                .and_then(|_| inverse(resources, resource.info(), relation).map(|_| ()))
            {
                problems.push(problem);
            }
            if let RelationKind::MorphTo { type_column, id_column } = relation.kind
                && resource.has_form()
                && resource.has_field(type_column) != resource.has_field(id_column)
            {
                let info = resource.info();
                let (has, lacks) = match resource.has_field(type_column) {
                    true => (type_column, id_column),
                    false => (id_column, type_column),
                };
                problems.push(format!(
                    "the input of `{}` has the field `{has}` but no `{lacks}`, and `{}::{}` needs both to name a record; add it, or leave both out",
                    info.plural, info.model_name, relation.name
                ));
            }
        }
        for name in resource.sorted_aggregates() {
            let info = resource.info();
            let relation = resource.relations().iter().find(|relation| relation.name == name);
            if relation.is_some_and(|relation| matches!(relation.kind, RelationKind::Owned { through: true, .. })) {
                problems.push(format!(
                    "the table of `{}` sorts by a value of `{name}`, which goes through others; sort it by its count or whether there are any",
                    info.plural
                ));
                continue;
            }
            let back = relation.and_then(|relation| inverse(resources, info, relation).ok().flatten());
            if back.is_none() {
                problems.push(format!(
                    "the table of `{}` sorts by a value of `{name}`, related records that don't list a belongs-to back to `{}`; list it in `relations(..)` of their resource",
                    info.plural, info.model_name
                ));
            }
        }
        for list in resource
            .lists()
            .iter()
            .filter(|list| list.named && list.create && !list.linked)
        {
            let Some(relation) = resource
                .relations()
                .iter()
                .find(|relation| relation.name == list.relation)
            else {
                continue;
            };
            let Some(tie) = tie(resources, resource.info(), relation) else {
                continue;
            };
            let Tie { child, foreign_key, .. } = tie;
            // A morph-many's list only shows its records when the input has neither column.
            if tie.kind.is_none() && child.has_form() && !child.has_field(foreign_key) {
                let info = resource.info();
                problems.push(format!(
                    "the list `{}` of `{}` creates records whose `{foreign_key}` ties them to the {}, but the input of `{}` has no field `{foreign_key}`; add one, or say `.without_create()`",
                    list.relation,
                    info.plural,
                    info.model_name,
                    child.info().plural
                ));
            }
        }
        for list in resource
            .lists()
            .iter()
            .filter(|list| !list.linked && (list.attach || list.detach))
        {
            problems.extend(refuses_moves(resources, resource.as_ref(), list));
        }
    }
    assert!(problems.is_empty(), "Navis: {}", problems.join("\nNavis: "));
}

/// Why `list`, a has-many's of `parent`, can't attach or detach as it says; `None` when it can.
fn refuses_moves(
    resources: &BTreeMap<String, Arc<dyn AnyResource>>,
    parent: &dyn AnyResource,
    list: &ListSpec,
) -> Option<String> {
    let info = parent.info();
    let relation = parent
        .relations()
        .iter()
        .find(|relation| relation.name == list.relation)?;
    let said = match (list.attach, list.detach) {
        (true, true) => "`.attachable().detachable()`",
        (true, false) => "`.attachable()`",
        _ => "`.detachable()`",
    };
    let why = match tie(resources, info, relation) {
        Some(tie) => tie
            .columns()
            .find_map(|column| tie.child.refuses_tie(column, list.detach))?,
        None if matches!(relation.kind, RelationKind::Owned { through: true, .. }) => {
            "its relation goes through others, so no column of its records ties them to this one".to_owned()
        }
        None => format!(
            "its records have no belongs-to or morph-to back to `{}`, whose column would change; name it in `relations(..)` of their resource",
            info.model_name
        ),
    };
    Some(format!(
        "the list `{}` of `{}` says {said}, but {why}",
        list.relation, info.plural
    ))
}

/// The resources a relation of `parent`'s model leads to: one for a relation to one model, every
/// resource whose model the enum lists for a morph-to.
pub(crate) fn related_resources<'a>(
    resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    parent: &Info,
    relation: &RelationSpec,
) -> Result<Vec<&'a Arc<dyn AnyResource>>, String> {
    let path = format!("`{}::{}`", parent.model_name, relation.name);
    match relation.related {
        Related::Model { model, name } => match resource::of_model(resources, model) {
            Ok(Some(found)) => Ok(vec![found]),
            Ok(None) => Err(format!(
                "{path} of `{}` leads to `{name}`, which has no resource; add one (`const IN_MENU: bool = false` keeps it out of the menu)",
                parent.plural
            )),
            Err(problem) => Err(format!("{path} of `{}`: {problem}", parent.plural)),
        },
        Related::Morph { parses } => {
            let found: Vec<_> = resources
                .values()
                .filter(|resource| parses(resource.info().morph))
                .collect();
            if found.is_empty() {
                return Err(format!(
                    "{path} of `{}` is a morph-to none of whose models has a resource; add one",
                    parent.plural
                ));
            }
            for resource in &found {
                resource::of_morph(resources, resource.info().morph)
                    .map_err(|problem| format!("{path} of `{}`: {problem}", parent.plural))?;
            }
            Ok(found)
        }
    }
}

/// What ties a record of a related resource to its parent, by its belongs-to or morph-to back.
#[derive(Clone, Copy)]
pub(crate) struct Tie<'a> {
    /// The related resource.
    pub child: &'a Arc<dyn AnyResource>,
    /// The column that holds the parent's value.
    pub foreign_key: &'static str,
    /// The parent's column that value is of, the key without one.
    pub owner: Option<Owner>,
    /// By a morph-to, the column that holds what the parent is, and the name it holds for it.
    pub kind: Option<(&'static str, &'static str)>,
}

impl Tie<'_> {
    /// The columns that tie the record.
    pub(crate) fn columns(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.foreign_key).chain(self.kind.map(|(column, _)| column))
    }
}

/// What ties a record of the related resource of `parent`'s relation to its parent; `None` when
/// it has no relation back.
pub(crate) fn tie<'a>(
    resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    parent: &Info,
    relation: &RelationSpec,
) -> Option<Tie<'a>> {
    let back = inverse(resources, parent, relation).ok().flatten()?;
    let child = related_resources(resources, parent, relation)
        .ok()?
        .into_iter()
        .next()?;
    let spec = child.relations().iter().find(|candidate| candidate.name == back)?;
    match spec.kind {
        RelationKind::BelongsTo { foreign_key, owner } => Some(Tie {
            child,
            foreign_key,
            owner,
            kind: None,
        }),
        RelationKind::MorphTo { type_column, id_column } => Some(Tie {
            child,
            foreign_key: id_column,
            owner: None,
            kind: Some((type_column, parent.morph)),
        }),
        _ => None,
    }
}

/// The name of the related model's many-to-many back to `parent`'s model, for a many-to-many
/// of `parent`'s: `None` for other kinds, and when the related resource lists none or several.
pub(crate) fn many_back(
    resources: &BTreeMap<String, Arc<dyn AnyResource>>,
    parent: &Info,
    relation: &RelationSpec,
) -> Option<&'static str> {
    let RelationKind::ManyToMany { .. } = relation.kind else {
        return None;
    };
    let child = related_resources(resources, parent, relation)
        .ok()?
        .into_iter()
        .next()?;
    let mut back = child.relations().iter().filter(|candidate| {
        matches!(candidate.kind, RelationKind::ManyToMany { .. })
            && matches!(candidate.related, Related::Model { model, .. } if model == parent.model)
    });
    match (back.next(), back.next()) {
        (Some(one), None) => Some(one.name),
        _ => None,
    }
}

/// The name of the related model's relation back to `parent`'s, for a relation `parent`'s
/// records own: its belongs-to to the parent's model, or its morph-to whose enum lists it.
/// `None` when there is none, which makes the relation read-only, for a relation through
/// others, and for other kinds.
pub(crate) fn inverse(
    resources: &BTreeMap<String, Arc<dyn AnyResource>>,
    parent: &Info,
    relation: &RelationSpec,
) -> Result<Option<&'static str>, String> {
    let RelationKind::Owned { by, through: false } = relation.kind else {
        return Ok(None);
    };
    let Some(child) = related_resources(resources, parent, relation)?.into_iter().next() else {
        return Ok(None);
    };
    let path = format!("`{}::{}`", parent.model_name, relation.name);
    let back: Vec<&RelationSpec> = child
        .relations()
        .iter()
        .filter(|candidate| match (&candidate.kind, candidate.related) {
            (RelationKind::BelongsTo { .. }, Related::Model { model, .. }) => model == parent.model,
            (RelationKind::MorphTo { .. }, Related::Morph { parses }) => parses(parent.morph),
            _ => false,
        })
        .collect();
    let child_info = child.info();
    if let Some(by) = by {
        return match back.iter().find(|candidate| candidate.method == by) {
            Some(found) => Ok(Some(found.name)),
            None => Err(format!(
                "{path} of `{}` says `by` a relation of `{}` that `{}` doesn't list as one leading back to `{}`; list it in `relations(..)` of `{}`",
                parent.plural, child_info.model_name, child_info.plural, parent.model_name, child_info.plural
            )),
        };
    }
    match back.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.name)),
        many => Err(format!(
            "{path} of `{}`: `{}` has {} relations back to `{}` ({}); say which: `{}(by = {}::{})`",
            parent.plural,
            child_info.model_name,
            many.len(),
            parent.model_name,
            many.iter()
                .map(|candidate| format!("`{}`", candidate.name))
                .collect::<Vec<_>>()
                .join(", "),
            relation.name,
            child_info.model_name,
            many[0].name
        )),
    }
}
