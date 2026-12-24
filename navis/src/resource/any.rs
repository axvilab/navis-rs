//! The face of a resource the panel's routes use, whatever its model, and the values it trades in.

use std::borrow::Cow;

use super::*;

pub(super) type Boxed<'a, T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

/// A resource of any model, as the panel's routes use it.
pub(crate) trait AnyResource: Send + Sync {
    fn info(&self) -> &Info;

    /// The relations the resource names.
    fn relations(&self) -> &[RelationSpec];

    /// The related lists under a record's form.
    fn lists(&self) -> &[ListSpec];

    /// How the related lists show when there are several, when the resource says.
    fn related_layout(&self) -> Option<crate::relation::RelatedLayout>;

    /// How many of `base`'s records, another record's related records of this resource's model,
    /// the user sees: the count a related list's tab shows.
    fn related_count<'a>(&'a self, request: &'a Request, base: &(dyn Any + Send)) -> Boxed<'a, u64>;

    /// Whether its list opens on a part of its records: on its first tab, without one of them all.
    fn opens_narrowed(&self) -> bool;

    /// Whether its table says how many rows it has.
    fn counted(&self) -> bool;

    /// Whether its own list opens as its user left it, where the panel says `panel`: `None` where no
    /// list can.
    fn remembers(&self, panel: Option<bool>) -> bool;

    /// Whether users save views of its list, in a panel that has them.
    fn saves_views(&self) -> bool;

    /// The address of its list in the state `left`, which its user left it at, as far as the table
    /// still has it for them; `None` when nothing of it is left, or `asked`, the state the address
    /// asks for, says anything of the table.
    fn reopened<'a>(
        &'a self,
        request: &'a Request,
        asked: &'a ListState,
        left: &'a str,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<String>>;

    /// Keeps the rules of the related resources' own columns its tables show, with every resource
    /// of the panel known.
    fn borrow_rules(&self, resources: &BTreeMap<String, Arc<dyn AnyResource>>);

    /// The rules of its table's column of the model's `column`, which another table's column that
    /// shows or adds it up obeys; none when the table has no such column.
    fn column_rules(&self, column: &str) -> Rules;

    /// The form's fields `.allowed(..)` keeps from the user of `request`, which no form of theirs
    /// has: what comes for them anyway is dropped before anything reads it.
    fn withheld_fields(&self, request: &Request) -> laravel::Result<Vec<&'static str>>;
    /// The form's two fields of each morph-to: of what its record is, and of its key.
    fn morph_fields(&self) -> Vec<(&'static str, &'static str)>;

    /// What stands in the input for the fields kept from the user of `request`: the values of the
    /// record with this key, or, for a new record, nothing in the lists its struct can't do
    /// without.
    fn stand_ins<'a>(&'a self, request: &'a Request, key: Option<&'a str>, seen: Seen<'a>) -> Boxed<'a, StartValues>;

    /// The table's column `name`, when its cells are edited in place and the user of `request` is
    /// allowed both the column and its field.
    fn cell_column<'a>(&'a self, request: &'a Request, name: &'a str) -> Boxed<'a, Option<&'static str>>;

    /// Takes the record with this key to another place among the records of `base`, a relation as a
    /// boxed query, or of the resource, in the order its users give them: as a whole or not at all.
    /// A 403 when the user may not change the record.
    fn move_row<'a>(
        &'a self,
        request: &'a Request,
        base: Option<Box<dyn Any + Send>>,
        key: &'a str,
        to: &'a RowPlace,
    ) -> Boxed<'a, Moved>;

    /// What the form for the record with this key sends with nothing changed, every digit of it,
    /// and what stands in for the fields kept from the user: what a cell's save lays its value
    /// over. `None` when there is no such record; a 403 when the user may not change it.
    fn form_of_record<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        seen: Seen<'a>,
    ) -> Boxed<'a, Option<StartValues>>;

    /// What the form of the record with the key `key` would send now with nothing changed, when the
    /// user may edit it.
    fn drawn_fields<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        reader: Reader<'a>,
    ) -> Boxed<'a, Option<Vec<crate::routes::DrawnField>>>;

    /// Why none of its records can be saved with only `field`, the column that ties them to another
    /// record, changed, or, when `detached`, emptied, as a message at start says it.
    fn refuses_tie(&self, field: &str, detached: bool) -> Option<String>;

    /// The records with these keys that `picker` offers the user of `request`, locked until the
    /// transaction ends when asked to be.
    fn picked_lines<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        keys: &'a [String],
        lock: bool,
    ) -> Boxed<'a, Vec<Record>>;

    /// What `line`, a record of this resource's model, holds in `column`, as a form sends it.
    fn line_value(&self, line: &Record, column: &str) -> String;

    /// Whether the resource's form has a field of this name.
    fn has_field(&self, name: &str) -> bool;

    /// The related lists of the record with this key, when the user may read it on its own
    /// page or change it, and whether they may read it there and change it: `None` when there
    /// is no such record, or neither page; a 403 when the policy refuses both.
    fn lists_of<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    ) -> Boxed<'a, Option<ListsOf>>;

    /// Whether every record of these keys is among `base`'s, another record's related records of
    /// this resource's model, and among those the user of `request` sees: one query.
    fn holds<'a>(&'a self, request: &'a Request, base: Box<dyn Any + Send>, keys: &'a [String]) -> Boxed<'a, bool>;

    /// What `handler` takes besides its context, which a route reads only when it asks.
    fn takes(&self, handler: Handler<'_>) -> crate::parent::Takes;

    /// Stops at start when a handler or an action's closure takes what it can never get: the
    /// parent of a list none of `resources` shows, a copy without [`Action::replicate`](crate::Action::replicate).
    fn check_needs(&self, resources: &BTreeMap<String, Arc<dyn AnyResource>>);

    /// The table of the records of `base`, another record's related records of this resource's
    /// model, at the state the address asks for: a related list, which shows neither the column
    /// `left_out` that ties them to that record nor its filter, and whose rows do no more than
    /// `limits` allow.
    fn related_list<'a>(
        &'a self,
        request: &'a Request,
        base: Box<dyn Any + Send>,
        left_out: Option<&'static str>,
        limits: Limits,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, TableView>;

    /// Every record the list at `address` matches, over all its pages: the resource's own list, or
    /// the related list of `related`'s records, without what it leaves out. The address is read as
    /// the list's page reads it, and `None` unless it is the very one that page writes: a filter or
    /// a tab the table or this user doesn't have any more would else let in the records it kept
    /// out. `None` too when the table doesn't count its records.
    fn matching<'a>(
        &'a self,
        request: &'a Request,
        related: Option<(Box<dyn Any + Send>, Option<&'static str>)>,
        address: &'a str,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<list::Matched>>;

    /// The records a list among a page's blocks asks for, as the table shows them: those its
    /// query keeps that the user sees, with what the user may do to each row.
    fn record_list<'a>(
        &'a self,
        request: &'a Request,
        asked: &'a crate::block::Records,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, TableView>;

    /// The to-many columns of its table sorted by a sum or another value of a column of the
    /// related records, by the relation's name: such a sort follows the relation back.
    fn sorted_aggregates(&self) -> Vec<&'static str>;

    /// Whether the resource names a policy.
    fn has_policy(&self) -> bool;

    /// Asks the database which of the model's columns is unique, for its records' default
    /// titles; once per table.
    fn learn_title(&self) -> Boxed<'_, ()>;

    /// Stops at start when a field of its form or an action's form spans more columns than
    /// its section has, `panel` being the panel's columns.
    fn check_columns(&self, panel: crate::form::Columns);

    /// Stops at start when one of its handlers, its `allowed` or an action's closure, `allowed`
    /// or policy is written for another type of user than the panel's, `panel`.
    fn check_users(&self, panel: crate::user::UserType);

    /// Whether the user of `request` may see the resource.
    fn may_view<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool>;

    /// How many records the user of `request` sees: one count query.
    fn count<'a>(&'a self, request: &'a Request) -> Boxed<'a, u64>;

    /// The table at the state the address asks for, with what the user may do to each row.
    fn list<'a>(&'a self, request: &'a Request, state: &'a ListState, cx: &'a ViewContext<'a>) -> Boxed<'a, TableView>;

    /// What the user chose in the table's column manager after it was sent as a form, from
    /// what they had chosen before.
    fn choose_columns<'a>(&'a self, request: &'a Request, kept: &'a Choices, sent: &'a Sent) -> Boxed<'a, Choices>;

    /// The table at the state the address asks for, every page of it, as a CSV download;
    /// `None` when the table isn't offered for download. With `keys`, only the records of these
    /// keys the user sees, in the order `state` asks for.
    fn export<'a>(
        &'a self,
        request: &'a Request,
        state: &'a ListState,
        keys: Option<&'a [String]>,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<Download>>;

    /// Whether its table searches any column, as far as its definition says.
    fn searches(&self) -> bool;

    /// The first records the table's own search finds at `state`, at most `limit`, for the panel's
    /// search: those in the scope of the user of `request` that its policy lets them view.
    fn search<'a>(
        &'a self,
        request: &'a Request,
        state: &'a ListState,
        limit: usize,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Vec<crate::SearchResult>>;

    /// Whether the resource has a form to create and edit records with.
    fn has_form(&self) -> bool;
    /// How users import records from a CSV file, when they may.
    fn import(&self) -> Option<crate::import::ImportSpec>;

    /// What another table's columns of relations to this resource's model show, for a download:
    /// the records the user of `request` sees, by their value in `owner` (the key by default),
    /// with the resource's title and their columns `shows`.
    fn titles<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        shows: Vec<&'static str>,
    ) -> Boxed<'a, TitleLookup>;

    /// What another table's columns of relations to this resource's model show on a page: the
    /// records the user of `request` sees whose value in `owner` (the key by default) is one of
    /// `values`, with the resource's title, their columns `shows`, and whether the user may
    /// change them.
    fn records<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        shows: &'a [&'static str],
        values: Vec<laravel::db::Value<'static>>,
    ) -> Boxed<'a, HashMap<String, Titled>>;

    /// How the resource's table shows its model's column `column`, which another table's column
    /// of a relation showing that column borrows.
    fn look(&self, column: &str) -> Option<Look<'_>>;

    /// The condition that keeps the records of this resource's model the user of `request` sees,
    /// and that a search for the term finds, when one is given, by the resource's own search:
    /// for a query that reaches them through another table's relation.
    fn keeps<'a>(
        &'a self,
        request: &'a Request,
        search: Option<(&'a str, &'a crate::i18n::Names<'a>)>,
    ) -> Boxed<'a, laravel::db::Condition>;

    /// What a related query of this model keeps of the records the user of `request` sees
    /// among those `keys` name, as an address writes them: what a to-many filter by records
    /// asks of a row's related records.
    fn keeps_picked<'a>(&'a self, request: &'a Request, keys: &'a [String]) -> Boxed<'a, laravel::db::Condition>;

    /// The condition that keeps the records of this resource's model a picker offers the user
    /// of `request`: those they see, narrowed as the field asks. The links a field of many may
    /// change; the others stay as they are.
    fn keeps_offered<'a>(&'a self, request: &'a Request, picker: &'a form::Picker)
    -> Boxed<'a, laravel::db::Condition>;

    /// The name the model's key goes by in its JSON.
    fn key_field(&self) -> &'static str;

    /// The aggregate `function` of the column `column` over the records the user of `request`
    /// sees whose `foreign_key` holds the value in the column `outer` of another table's row,
    /// and whose column `kind` names holds that kind, to sort its rows by.
    fn aggregate_value<'a>(
        &'a self,
        request: &'a Request,
        back: PointsBack,
        function: Function,
        column: &'static str,
        outer: String,
    ) -> Boxed<'a, laravel::db::Expr>;

    /// The keys of the records the user of `request` sees: a query another table's column is
    /// compared with.
    fn seen_keys<'a>(&'a self, request: &'a Request) -> Boxed<'a, Builder>;

    /// The values in `owner` (the key by default) of the records the user of `request` sees
    /// that a search for `term` finds, by their column `show` or by the resource's own search:
    /// a query another table's key column is compared with.
    fn found<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        show: Option<&'static str>,
        term: &'a str,
        names: &'a crate::i18n::Names<'a>,
    ) -> Boxed<'a, Builder>;

    /// The values in `owner` (the key by default) of the records the user of `request` sees
    /// among those `keys` name, as an address writes them: what a filter by records keeps.
    fn picked<'a>(&'a self, request: &'a Request, owner: Option<Owner>, keys: &'a [String]) -> Boxed<'a, Builder>;

    /// The records the user of `request` sees among those `keys` name, titled by the resource:
    /// what a filter by records says it is set to. One query.
    fn picked_records<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<Owner>,
        keys: &'a [String],
    ) -> Boxed<'a, Vec<Offered>>;

    /// The column `show` of the record the user of `request` sees whose value in `owner` (the
    /// key by default) is in the column `outer` of another table's row, to sort its rows by.
    fn sort_value<'a>(
        &'a self,
        request: &'a Request,
        owner: Option<&'static str>,
        show: &'static str,
        outer: String,
    ) -> Boxed<'a, laravel::db::Expr>;

    /// Where the form opens: for an existing record when `editing`.
    fn place(&self, editing: bool) -> Place;

    /// How the window its form or its record opens in looks, when the resource says.
    fn window(&self, of: WindowOf) -> Option<&crate::Window>;

    /// What the resource's form says of closing on a click beside its dialog and of warning
    /// about changes not saved.
    fn form_guards(&self) -> (Option<bool>, Option<bool>);

    /// Whether the resource's form checks its fields as they are filled in, when it says.
    fn form_precognitive(&self) -> Option<bool>;

    /// Where the resource's form goes once saved, when it says: for an existing record when
    /// `editing`.
    fn after_save(&self, editing: bool) -> Option<form::AfterSave>;

    /// Whether the resource's form for a new record offers "Create & create another".
    fn creates_another(&self) -> bool;

    /// Whether the user of `request` may create a record: the resource has a form and its policy
    /// agrees.
    fn may_create<'a>(&'a self, request: &'a Request) -> Boxed<'a, Answer>;

    /// Whether the user of `request` sees the record with this key: it exists and is in their
    /// scope. One query.
    fn sees<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool>;

    /// The record with this key and its title, for a page of its own the application wrote:
    /// `None` when the user doesn't see it, a 403 when the policy doesn't let them read it.
    fn record_for_page<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, Option<(Record, String)>>;

    /// `record`, whose model is the resource's, as a page for records of any resource takes it.
    fn any_record(&self, record: &(dyn Any + Send + Sync)) -> Option<crate::AnyRecord>;

    /// Whether the user of `request` may change `record`, and delete it, as its own page asks.
    fn record_rights<'a>(&'a self, request: &'a Request, record: &'a Record) -> Boxed<'a, (Answer, Answer)>;

    /// Whether the user of `request` may change the record with this key: it is theirs to see
    /// and the policy agrees.
    fn may_update<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool>;

    /// Whether the user of `request` may open the own page of the record with this key: records
    /// have one, it is theirs to see and the policy agrees.
    fn may_view_record<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, bool>;

    /// Whether the resource has blocks of its own on screen `which`.
    fn has_screen(&self, which: crate::screen::Which) -> bool;

    /// The resource's own blocks on screen `which` for one visit of `request`, about `record` on
    /// the edit page and a record's page, `None` when it has none.
    fn screen<'a>(
        &'a self,
        which: crate::screen::Which,
        record: Option<&'a Record>,
        request: &'a Request,
    ) -> Boxed<'a, Option<crate::screen::Placed>>;

    /// The resource's badge in the menu for one visit, asked with its context, `None` when it
    /// has none.
    fn badge(&self, cx: &crate::page::ErasedPage) -> Boxed<'static, Option<crate::block::Badge>>;

    /// The row actions offered on the record's own form that the user of `request` may run on
    /// `record`, as its edit form or page read it, as buttons; Delete is the form's own. Without
    /// `deletes`, as when opened from a related list without delete, those allowed as deleting
    /// is are left out.
    fn record_actions<'a>(
        &'a self,
        request: &'a Request,
        record: &'a Record,
        deletes: bool,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Vec<ActionButton>>;

    /// Whether the user of `request` may run each of `asked`, a row action's address and a record's
    /// key, as a button outside the table shows it; plainly not on a record they don't see. One
    /// query.
    fn may_run_on<'a>(&'a self, request: &'a Request, asked: &'a [(String, String)]) -> Boxed<'a, Vec<Answer>>;

    /// The fields that wait for another in the form for a record, when `editing`, or for a new
    /// record, in the form's order, of those the user of `request` is allowed.
    fn waits(&self, request: &Request, editing: bool) -> laravel::Result<Vec<form::Wait>>;

    /// The fields of an action's form that wait for another, in the form's order.
    fn action_waits(&self, kind: Kind, slug: &str) -> Vec<form::Wait>;

    /// The picker of the form's field `field`, the key of a belongs-to the resource lists, when
    /// the user of `request` is allowed the field; `defaults` are the panel's. One that waits for
    /// another offers the records for that field's value, `given`, and none without it.
    fn picker(
        &self,
        request: &Request,
        field: &str,
        defaults: form::PickerDefaults,
        given: Option<&str>,
    ) -> laravel::Result<Option<form::Picker>>;

    /// The form's fields that pick a related record, of those the user of `request` is allowed.
    fn picker_fields(&self, request: &Request) -> laravel::Result<Vec<&'static str>>;

    /// The related model and column of the table's filter `name`, when it filters by the
    /// records of a belongs-to and the user of `request` is allowed it.
    fn records_filter(&self, request: &Request, name: &str) -> laravel::Result<Option<(TypeId, Option<Owner>)>>;

    /// A page of the records a picker of this resource's model offers: those the user of
    /// `request` sees, narrowed as the field asks, found by the resource's search.
    fn pick<'a>(&'a self, request: &'a Request, asked: Pick<'a>) -> Boxed<'a, Picked>;

    /// What a picker of this resource's model shows in a form: every record it offers when they
    /// are few, else only the one picked now, `current`, by its value.
    fn offer<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        current: Option<&'a str>,
    ) -> Boxed<'a, Offering>;

    /// Whether a picker of this resource's model offers the record whose value is `value`.
    fn offers<'a>(&'a self, request: &'a Request, picker: &'a form::Picker, value: &'a str) -> Boxed<'a, bool>;

    /// Whether a picker of this resource's model offers every record whose key is among
    /// `values`. One query.
    fn offers_all<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        values: &'a [String],
    ) -> Boxed<'a, bool>;

    /// The records among `values`, by key, that a picker of this resource's model offers.
    fn offered_among<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        values: &'a [String],
    ) -> Boxed<'a, Vec<Offered>>;

    /// Every record a picker of this resource's model offers, when there are no more than `most`.
    fn offered_up_to<'a>(
        &'a self,
        request: &'a Request,
        picker: &'a form::Picker,
        most: u64,
    ) -> Boxed<'a, Option<Vec<Offered>>>;

    /// The keys of the records the user of `request` sees whose value in `by` is `value`, two at the
    /// most.
    fn keys_with<'a>(&'a self, request: &'a Request, by: Owner, value: &'a str) -> Boxed<'a, Vec<String>>;

    /// The columns whose values no two records share, as the database says.
    fn unique_columns<'a>(&'a self) -> Boxed<'a, Vec<&'static str>>;

    /// The value the record with this key holds in the column `column`, as a form sends it.
    fn stored<'a>(&'a self, request: &'a Request, key: &'a str, column: &'a str) -> Boxed<'a, Option<String>>;

    /// What the form for the record with this key shows in `field`, as its box sends it; `None`
    /// when there is no such record among those the user sees, or no such field.
    fn shown_value<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        field: &'a str,
        reader: Reader<'a>,
    ) -> Boxed<'a, Option<String>>;

    /// The times of the record with this key, as its form shows them, or the form of its row
    /// action `action`, and as the record keeps them. No query when the form edits none.
    fn exact_times<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        action: Option<&'a str>,
        reader: Reader<'a>,
    ) -> Boxed<'a, Vec<form::ExactTime>>;

    /// The form for a new record.
    fn new_form<'a>(&'a self, request: &'a Request, reader: Reader<'a>) -> Boxed<'a, Vec<SectionView>>;

    /// The form for a new record filled from `source`, the record [`original_of`](Self::original_of)
    /// read.
    fn replica_form<'a>(
        &'a self,
        request: &'a Request,
        source: &'a crate::parent::FoundOriginal,
        except: &'a [&'a str],
        reader: Reader<'a>,
    ) -> Boxed<'a, Vec<SectionView>>;

    /// The record with this key a copy starts from, by the resource's
    /// [`Action::replicate`](crate::Action::replicate): a 404 when the resource has no such
    /// action, creates no records or the user doesn't see the record, a 403 when they may not
    /// copy it.
    fn original_of<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, crate::parent::FoundOriginal>;

    /// The form for the record with this key. `None` when there is no such record; a 403 when
    /// the user may not change it.
    fn edit_form<'a>(&'a self, request: &'a Request, key: &'a str, reader: Reader<'a>) -> Boxed<'a, Option<EditForm>>;

    /// Where the record's own page opens, when records have one.
    fn view_place(&self) -> Option<Option<Place>>;

    /// The record with this key on its own page; `None` when there is none the user sees, or
    /// no such page, a 403 when the policy doesn't let the user read it.
    fn record_page<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<DrawnRecord>>;

    /// The records before and after the one with `key` in the resource's table at `state`.
    /// With that state as the table reads it.
    fn neighbours<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, (list::Neighbours, ListState)>;

    /// Each field of the form and the kind that reads what it sent.
    fn field_kinds(&self) -> Vec<(&'static str, crate::kind::Fills)>;
    /// What the form's boxes of `field` send for `value`, one the input struct holds.
    fn typed(
        &self,
        field: &str,
        value: &serde_json::Value,
        names: &crate::i18n::Names<'_>,
        zone: &TimeZone,
    ) -> Vec<(String, String)>;
    /// Its list as it opens on the day `today`, then with the tab `tab` open and `filters` set, each
    /// by its name; or what its table doesn't have.
    fn narrowed(&self, tab: Option<&str>, filters: &[(&'static str, Starts)], today: Date)
    -> Result<ListState, String>;
    /// The fields that hold money.
    fn money_fields(&self) -> Vec<Money>;
    /// Each field of the form and its label, as `names` words it.
    fn field_labels(&self, names: &crate::i18n::Names<'_>) -> Vec<(Cow<'static, str>, crate::i18n::Label)>;
    /// The lists and maps the form edits, and how.
    fn list_shapes(&self) -> Vec<(&'static str, ListShape)>;
    /// The fields of several files.
    fn file_lists(&self) -> Vec<&'static str>;
    /// The has-manys in `rows(..)`, whose records the form writes.
    fn row_fields(&self) -> Vec<&'static str>;

    /// What the form sent for its rows, `sent`: the form for the record of the first key, or for a
    /// new one, a copy of the second. Those in `left_out` aren't the form's to send.
    fn read_rows<'a>(
        &'a self,
        request: &'a Request,
        sent: &'a serde_json::Map<String, serde_json::Value>,
        keys: (Option<&'a str>, Option<&'a str>),
        left_out: &'a [&'static str],
        reader: Reader<'a>,
    ) -> Boxed<'a, ReadRows>;

    /// How a row's field picks its record, for a user of `request` who may save the pick: a 404
    /// when the form has no such field, a 403 when they may not write that row. `of` is the form's
    /// record and the row's, none for new ones.
    fn row_picker<'a>(
        &'a self,
        request: &'a Request,
        field: form::RowField<'a>,
        of: (Option<&'a str>, Option<&'a str>),
        reader: Reader<'a>,
    ) -> Boxed<'a, form::Picker>;

    /// The resource's records in `base`, another's relation as a boxed query: those rows are drawn
    /// from.
    fn lines<'a>(
        &'a self,
        request: &'a Request,
        base: Box<dyn Any + Send>,
        asked: LinesAsked,
    ) -> Boxed<'a, Vec<Record>>;

    /// Whether the user may do that to a record of rows: its policy's answer, whatever forms and
    /// buttons the resource has of its own.
    fn may_of_line<'a>(&'a self, request: &'a Request, of: OfLine<'a>) -> Boxed<'a, Answer>;

    /// The key, the title and the number in a column of a record of rows.
    fn line_key(&self, line: &Record) -> String;
    fn line_title(&self, line: &Record) -> String;
    fn line_number(&self, line: &Record, column: &str) -> Option<i64>;

    /// Deletes records removed from the rows of `parent`, as the resource's `destroy` does;
    /// answers with their files, for [`forget_line_files`](Self::forget_line_files).
    fn delete_lines<'a>(
        &'a self,
        request: &'a Request,
        parent: crate::parent::FoundParent,
        lines: Vec<Record>,
    ) -> Boxed<'a, LineFiles>;

    /// Removes the files of the records that are gone.
    fn forget_line_files(&self, files: LineFiles) -> Boxed<'_, ()>;

    /// The fields a form's draft never keeps: passwords, secrets and files.
    fn unkept_fields(&self) -> Vec<&'static str>;
    /// The columns of the record with this key that hold an encrypted value, each with its plain
    /// text, which the session never keeps.
    fn encrypted_values<'a>(&'a self, request: &'a Request, key: &'a str) -> Boxed<'a, Vec<(&'static str, String)>>;
    /// The password fields of the form for a record, which a browser sends empty when nobody
    /// typed a new password.
    fn password_fields(&self) -> Vec<&'static str>;
    /// The fields the form for a record, when `editing`, or for a new record, doesn't send:
    /// what comes for them anyway is dropped.
    fn unsent_fields(&self, request: &Request, editing: bool) -> laravel::Result<Vec<&'static str>>;
    /// The fields the form for a record, when `editing`, or for a new record, sends only while
    /// another field holds some value.
    fn conditions(&self, request: &Request, editing: bool) -> laravel::Result<Vec<Condition>>;

    /// What fields of the form for the record with this key are checked by before it is sent, when
    /// the user may edit it; without a key those of the form for a new record, when they may
    /// create one.
    fn form_check<'a>(
        &'a self,
        request: &'a Request,
        key: Option<&'a str>,
        names: crate::i18n::Names<'a>,
    ) -> Boxed<'a, FormCheck>;

    /// What its form is checked by: for a record there is when `editing`, else for a new one.
    fn input_check(&self, editing: bool) -> Option<form::FieldsCheck>;

    /// Creates a record from the request's input when the user may.
    ///
    /// `picking` is the picker of another form the record is created for: the record saved comes
    /// back as that picker offers it. `via` is the related list of another record it is created
    /// from: the record is kept only when that list then holds it. `hidden` are the fields hidden
    /// as the form was sent, whose files aren't stored.
    fn store<'a>(
        &'a self,
        request: &'a Request,
        sent: (Vec<&'static str>, SentRows),
        picking: Option<&'a form::Picker>,
        seen: Seen<'a>,
        via: Option<Via>,
    ) -> Boxed<'a, Saved>;

    /// Updates the record with this key from the request's input; `removed` names the file
    /// fields whose file the user asked to remove. `picking` is the picker of another form the
    /// record was changed from: the record saved comes back as that picker offers it. With `only`
    /// those columns alone are written, and no links.
    fn update<'a>(
        &'a self,
        request: &'a Request,
        key: &'a str,
        removed: Removed,
        picking: Option<&'a form::Picker>,
        seen: Seen<'a>,
        only: &'a [&'static str],
    ) -> Boxed<'a, Saved>;

    /// The action of this kind at `slug`, as the routes need to know it.
    fn action(&self, kind: Kind, slug: &str) -> Option<ActionInfo>;

    /// What a field of the action's form needs before its input struct reads what was sent.
    fn action_shapes(&self, kind: Kind, slug: &str) -> Shapes;
    /// The fields the action's form sends only while another field holds some value.
    fn action_conditions(&self, kind: Kind, slug: &str) -> Vec<Condition>;

    /// The records with these keys that the user may run the action on, with the action's form:
    /// what its page or dialog shows, and how many were refused or gone. `None` when the resource
    /// has no such action.
    fn action_page<'a>(
        &'a self,
        request: &'a Request,
        kind: Kind,
        slug: &'a str,
        keys: &'a [String],
        reader: Reader<'a>,
    ) -> Boxed<'a, Option<ActionPage>>;

    /// Runs the action at `slug` of the form's field `field`, for the record with this key or
    /// for a new one, on what the form holds now; its closure's arguments are extracted from
    /// `parts`, the visit's context in their extensions.
    fn field_action<'a>(
        &'a self,
        sent: (&'a Request, Parts),
        key: Option<&'a str>,
        field: &'a str,
        slug: &'a str,
        sent: FieldSent,
    ) -> Boxed<'a, FieldRan>;

    /// The most records a bulk action runs on at once.
    fn bulk_limit(&self) -> usize;

    /// What fields of the action's form are checked by before it is sent, when the user may run it
    /// on one of the records with these keys.
    fn action_form_check<'a>(
        &'a self,
        request: &'a Request,
        action: (Kind, &'a str),
        keys: &'a [String],
        names: crate::i18n::Names<'a>,
    ) -> Boxed<'a, FormCheck>;

    /// Runs the action on the records with these keys that exist and that the user may run it
    /// on, with what its form sent; its closure's arguments are extracted from `parts`, the
    /// visit's context in their extensions.
    fn run_action<'a>(
        &'a self,
        sent: (&'a Request, Parts),
        kind: Kind,
        slug: &'a str,
        keys: &'a [String],
    ) -> Boxed<'a, Ran>;
}

/// A record's related lists, as [`AnyResource::lists_of`] reads them for its user.
pub(crate) struct ListsOf {
    pub lists: Vec<ListBase>,
    /// Whether the user may read the record on its own page, and change it.
    pub viewable: bool,
    pub editable: bool,
    /// The record itself, for a handler that takes it as its parent.
    pub record: Arc<dyn Any + Send + Sync>,
}

/// A handler of a resource, as a route names it to ask what it takes.
#[derive(Clone, Copy)]
pub(crate) enum Handler<'a> {
    /// `create`, `store`, `edit`, `update` or `destroy`.
    Named(&'static str),
    /// A row or bulk action, by its address.
    Action(Kind, &'a str),
    /// A field's action: the field, and the action's address.
    Field(&'a str, &'a str),
}

/// A related list under a record, ready to be read.
pub(crate) struct ListBase {
    pub list: ListSpec,
    /// What the record is called.
    pub title: String,
    /// The relation's own query of the related model, boxed: the list's records.
    pub query: Box<dyn Any + Send>,
    /// What the list leaves out as leading back to the record: the related model's column that
    /// holds the record's value (its belongs-to back), or its many-to-many back.
    pub left_out: Option<&'static str>,
    /// What ties a new record to the record, when the list creates them.
    pub fill: Option<Fill>,
    /// How the list attaches records to the record and detaches its own, when it does either.
    pub links: Option<AttachBy>,
}

/// How a list attaches and detaches.
pub(crate) enum AttachBy {
    /// A many-to-many's: by the join table.
    Links(LinkOps),
    /// A has-many's: by a column of the related records.
    Moves(Moves),
}

impl AttachBy {
    /// The related records among which the list detaches (`linked`) or attaches.
    pub(crate) fn narrowing(&self, linked: bool) -> &form::Narrowing {
        match (self, linked) {
            (Self::Links(links), true) => &links.linked,
            (Self::Links(links), false) => &links.unlinked,
            (Self::Moves(moves), true) => &moves.own,
            (Self::Moves(moves), false) => &moves.others,
        }
    }
}

/// What a has-many's list does to a record it attaches or detaches: what ties it to its parent
/// gets this record's value, or nothing.
pub(crate) struct Moves {
    pub tie: Fill,
    /// The parent's column that value is of, the key without one.
    pub owner: Option<Owner>,
    /// The related records that are this record's, and all the others.
    pub own: form::Narrowing,
    pub others: form::Narrowing,
}

/// The keys of related records, as an address sends them, and the work done with them.
pub(crate) type KeysDo<T> = Arc<dyn Fn(Vec<String>) -> Pending<T> + Send + Sync>;

/// Changes the join row of one related record, by key, with a toggle's values.
pub(crate) type UpdateOne = Arc<dyn Fn(String, Box<dyn Any + Send>) -> Pending<u64> + Send + Sync>;

/// What a many-to-many's related list does with the links of one record.
#[derive(Clone)]
pub(crate) struct LinkOps {
    /// Links the records of these keys.
    pub attach: KeysDo<()>,
    /// Unlinks them.
    pub detach: KeysDo<u64>,
    /// Changes the join row of the record of this key with a toggle's values.
    pub update: UpdateOne,
    /// The join rows of these records, by key, when the list shows any of their columns.
    pub joins: Option<KeysDo<HashMap<String, serde_json::Value>>>,
    /// The related records linked to the record.
    pub linked: form::Narrowing,
    /// The related records not linked to it.
    pub unlinked: form::Narrowing,
}

/// The column of a related record that ties it to its parent, and the parent's value it holds.
#[derive(Clone, Debug)]
pub(crate) struct Fill {
    pub foreign_key: &'static str,
    pub value: String,
    /// For a record of a morph-many: the column that says what its parent is, and that kind.
    pub kind: Option<(&'static str, &'static str)>,
}

impl Fill {
    /// The columns that tie the record, each with what it holds.
    pub(crate) fn values(&self) -> impl Iterator<Item = (&'static str, &str)> {
        std::iter::once((self.foreign_key, self.value.as_str())).chain(self.kind)
    }
}

/// What a related list's rows may do, besides what the related resource's policy allows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub edit: bool,
    pub delete: bool,
    /// Whether its rows may be put in another order, where the table says so.
    pub order: bool,
    /// Whether the selected rows have actions.
    pub bulk: bool,
    /// Only the first record, as a card shows it: no count, actions or filters.
    pub one: bool,
}

/// A record created from a related list of another record: the list's records, as the
/// relation's own query, boxed, and the column that ties the record to the other, or, for a
/// many-to-many's list, what links the new record to the other.
pub(crate) struct Via {
    pub query: Box<dyn Any + Send>,
    pub foreign_key: &'static str,
    pub attach: Option<KeysDo<()>>,
}

/// The panel's resources and those the user sees, which saving a form's links needs.
#[derive(Clone, Copy)]
pub(crate) struct Seen<'a> {
    pub resources: &'a BTreeMap<String, Arc<dyn AnyResource>>,
    pub visible: &'a [String],
}

impl<'a> Seen<'a> {
    /// The resources the user sees of the models a morph-to leads to, whose morph names `parses`
    /// knows.
    pub(crate) fn kinds(self, parses: fn(&str) -> bool) -> impl Iterator<Item = &'a Arc<dyn AnyResource>> {
        self.resources.values().filter(move |related| {
            let info = related.info();
            parses(info.morph) && self.visible.contains(&info.slug)
        })
    }

    /// The resource of the model a morph-to names `morph`, when the user sees it.
    pub(crate) fn of_morph(self, morph: &str) -> Option<&'a dyn AnyResource> {
        let found = super::of_morph(self.resources, morph).ok().flatten()?;
        self.visible.contains(&found.info().slug).then_some(found.as_ref())
    }
}

/// What a picker asks a resource for.
pub(crate) struct Pick<'a> {
    /// The related column the picked value is, the key by default.
    pub owner: Option<&'static str>,
    pub search: &'a str,
    /// Counted from 1.
    pub page: u64,
    pub narrowing: Option<&'a form::Narrowing>,
    /// What the field calls each record, when not the resource's title.
    pub title: Option<&'a form::Titling>,
    /// Whether the field changes the picked record: each record says whether the user may.
    pub editable: bool,
    pub names: crate::i18n::Names<'a>,
}

/// One record a picker offers.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Offered {
    pub key: String,
    pub title: String,
    /// The record's own key, when the picker changes records and the user may change this one.
    pub edit: Option<String>,
}

/// A page of the records a picker offers.
#[derive(Debug)]
pub(crate) struct Picked {
    pub records: Vec<Offered>,
    /// Another page follows.
    pub more: bool,
}

/// How many records a picker shows at a time.
pub(crate) const PICK_PAGE: u64 = 20;

/// A picker lists every record it offers up to this many; above, it asks for them as the user
/// types.
pub(crate) const PRELOAD: u64 = 50;

/// What a picker shows in a form.
pub(crate) struct Offering {
    /// Every record it offers, when they are few.
    pub all: Option<Vec<Offered>>,
    /// The record picked now, when it is offered.
    pub current: Option<Offered>,
}

/// What a resource's window shows.
#[derive(Clone, Copy, Debug)]
pub(crate) enum WindowOf {
    /// Its form, for a new record or for one.
    Form,
    /// A record, read only.
    Record,
}

/// Where an action runs: on one record, or on the selected ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Row,
    Bulk,
}

impl Kind {
    /// The part of the address the actions of this kind are under.
    pub(crate) const fn path(self) -> &'static str {
        match self {
            Self::Row => "actions",
            Self::Bulk => "bulk",
        }
    }
}

/// An action, as the routes need to know it.
pub(crate) struct ActionInfo {
    /// Its label, as the application wrote it.
    pub label: String,
    pub color: Color,
    pub confirm: Option<String>,
    /// What running it does, said under the question or the window's heading.
    pub explain: Option<String>,
    /// How its window looks, when the action says, and where its form opens.
    pub window: Option<crate::Window>,
    pub place: Place,
    /// It asks for something in a form first.
    pub asks: bool,
    /// What its form says of closing on a click beside it and of warning about changes.
    pub guards: (Option<bool>, Option<bool>),
    /// Whether its form checks its fields as they are filled in, when it says.
    pub precognitive: Option<bool>,
    /// It is [`Action::replicate`](crate::Action::replicate), with the columns the copy leaves
    /// out: it opens the form for a new record instead of running.
    pub replicate: Option<Vec<&'static str>>,
    /// It is allowed as deleting is: the built-in delete, or `.permission(Permission::Delete)`.
    pub deletes: bool,
}

/// An action's page or dialog: its question and form, and the records it runs on.
pub(crate) struct ActionPage {
    /// What the records are called; one for a row action.
    pub titles: Vec<String>,
    /// The keys of the records the user may run it on.
    pub keys: Vec<String>,
    pub sections: Vec<SectionView>,
    /// The records the user may not run it on.
    pub refused: Refusals,
    /// How many of the keys name no record, such as one deleted meanwhile.
    pub gone: u64,
}

/// What a form sent to one of its fields' actions.
pub(crate) struct FieldSent {
    /// Everything the form holds, as typed.
    pub values: serde_json::Map<String, serde_json::Value>,
    /// Its question was answered.
    pub confirmed: bool,
}

/// What a field's action did.
pub(crate) enum FieldRan {
    Done(Done),
    /// It asks first: its question, what running it does and its label, as the application
    /// wrote them, its colour, and what the record is called (none in the form for a new record).
    Asks {
        question: String,
        explain: Option<String>,
        label: String,
        color: &'static str,
        title: Option<String>,
    },
}

/// What running an action did.
pub(crate) enum Ran {
    /// It ran on `ran` records; `refused` were left out, as the user may not run it on them, and
    /// `gone` keys named no record.
    Done {
        done: Done,
        ran: u64,
        refused: Refusals,
        gone: u64,
    },
    /// What the action's form sent broke its input struct's rules; nothing ran.
    Invalid(InvalidInput),
}

/// What the user asked to remove from a record's file fields: the file of a field of one, and
/// stored files of a field of several.
#[derive(Debug, Default)]
pub(crate) struct Removed {
    pub fields: Vec<String>,
    pub files: Vec<String>,
    /// The fields hidden as the form was sent, whose files stay as they are.
    pub hidden: Vec<&'static str>,
    /// The rows it sent for the has-manys it writes.
    pub rows: SentRows,
}

/// The form for an existing record.
pub(crate) struct EditForm {
    /// The marks of the values it is drawn with, which tell a save what others changed since.
    pub marks: String,
    /// What the record is called.
    pub title: String,
    pub sections: Vec<SectionView>,
    /// Whether the user may delete the record, so the form offers it.
    pub deletable: Answer,
    /// Whether the record has its own page the user may open, which its breadcrumbs lead to.
    pub viewable: bool,
    /// The related lists under the form.
    pub lists: Vec<ListBase>,
    /// The record itself, for the actions offered on it.
    pub record: Record,
}

/// A record of whichever model a resource shows, kept to be asked about again in the same
/// request instead of being read once more.
pub(crate) type Record = Box<dyn Any + Send + Sync>;

/// A record's own page.
pub(crate) struct DrawnRecord {
    /// What the record is called.
    pub title: String,
    pub sections: Vec<EntrySection>,
    /// Whether the user may change the record, and delete it.
    pub editable: Answer,
    pub deletable: Answer,
    /// The cards and related lists under its values.
    pub lists: Vec<ListBase>,
    /// Its edit form, to show disabled in place of its values.
    pub form: Option<Vec<SectionView>>,
    /// The record itself, for the actions offered on it.
    pub record: Record,
}

/// What saving a form did.
pub(crate) enum Saved {
    /// Written: the record's key, as an address writes it, and a record created for a picker,
    /// as that picker offers it.
    Done(String, Option<Offered>),
    /// The input broke the input struct's rules; nothing was written.
    Invalid(InvalidInput),
    /// There is no record with that key.
    Missing,
    /// Created from a related list that then didn't hold it: nothing was written. The column
    /// that tied it to the list's record.
    Outside(&'static str),
}
