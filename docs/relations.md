---
title: Relations
order: 3
---

# Relations

A resource shows the relations its model declares: a belongs-to as a picker in the form, a
column and a filter; a has-many or many-to-many as a list under the record's form, a column of
titles or of a count or total, and a filter; a record of one as a card under the form. Every
related record is read through its own resource, so its scope, policy and title apply wherever
it shows.

The panel works with belongs-to, has-one, has-many and many-to-many relations, and with
has-one-through and has-many-through, which it only reads. A morph-one or morph-many works as a
has-one or has-many does, and a morph-to is a column, a filter and a field: see
[Morph relations](#morph-relations).

## The example

The code on this page is a shop: customers place orders, an order has lines, a line names a
product, and products are shown in collections.

```rust
#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub city: String,
    #[has_many]
    pub orders: HasMany<Order>,
    #[has_many_through(Customer::orders, Order::lines)]
    pub lines: HasManyThrough<OrderLine>,
    #[has_one_through(Customer::orders, Order::lines, latest_of_many)]
    pub last_purchase: HasOneThrough<Option<OrderLine>>,
    #[belongs_to_many(table = "wishlists")]
    pub wishlist: BelongsToMany<Product>,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer_id: i64,
    pub status: OrderStatus,
    pub total_cents: i64,
    pub placed_at: Timestamp,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    #[has_many]
    pub lines: HasMany<OrderLine>,
}

#[model]
pub struct OrderLine {
    pub id: i64,
    pub order_id: i64,
    pub product_id: i64,
    pub quantity: i32,
    pub price_cents: i64,
    #[belongs_to]
    pub order: BelongsTo<Order>,
    #[belongs_to]
    pub product: BelongsTo<Product>,
}
```

Products and collections are a many-to-many with a join row of its own:

```rust
#[model]
pub struct Collection {
    pub id: i64,
    pub name: String,
    #[belongs_to_many]
    pub products: BelongsToMany<Product, Placement>,
}

/// How a product sits in a collection.
#[join_row(table = "collection_product")]
pub struct Placement {
    #[default]
    pub featured: bool,
}
```

## Naming the relations

A resource names the relations it shows in its attribute. Each name is the model's own method,
so a typo doesn't compile, and the panel works out the kind from the method's type:

```rust
#[navis::resource(input = StoreOrder, relations(customer, lines))]
```

`customer` is a belongs-to here, because the model's `customer_id` column holds its key; `lines`
is a has-many. A relation the attribute doesn't name isn't shown anywhere.

Every related model needs a resource of its own: the panel reads related records through it.
A resource whose records are only reached through others stays out of the menu:

```rust
pub struct OrderLines;

#[navis::resource(input = StoreOrderLine, relations(order, product))]
impl Resource for OrderLines {
    type Model = OrderLine;
    const IN_MENU: bool = false;
}
```

A name may take settings in brackets:

- `join = Placement` names a many-to-many's join row, as the model declares it:

  ```rust
  #[navis::resource(input = StoreCollection, relations(products(join = Placement)))]
  ```

- `by = Reply::topic` says which relation of the related model leads back, when it has two. A
  reply here belongs to its topic and may quote another one, so the topic's replies say which
  one makes a reply theirs:

  ```rust
  #[navis::resource(relations(replies(by = Reply::topic)))]
  ```

  Without `by`, the application stops at start and names the fix.

- `owner = Customer::email` names the related model's column a belongs-to's key holds, when it
  isn't the key. A review names its customer by email:

  ```rust
  #[navis::resource(input = StoreReview, relations(customer(owner = Customer::email)))]
  ```

- `through = Customer::orders` marks a has-many-through or has-one-through, naming the model's
  relation it goes through first. See [Relations through others](#relations-through-others).

A many-to-many whose links the form writes is named in `sync(..)` instead; see
[Many-to-many in forms](#many-to-many-in-forms).

The panel checks the relations at start: each leads to a model with exactly one resource, and a
has-many's way back is the related resource's one belongs-to to this model, or the one `by`
names. Anything else stops the application with a message that says what to change.

## Pickers

The field of a named belongs-to's key is a picker: the related records to choose from, titled
by their resource. A generated form labels it by the relation ("Customer", not "Customer id").
In a form of your own, name the relation:

```rust
fn form(form: Form<Order>) -> Form<Order> {
    form.field(Order::number)
        .field(Order::customer)
        .options(|customers: Builder<Customer>| customers.filter(Customer::city.ne("")))
        .record_title(|customer: &Customer| format!("{} — {}", customer.name, customer.city))
        .creatable(true)
        .editable(true)
        .field(Order::status)
        .field(Order::total_cents)
        .label("Total")
        .money_minor(Currency::USD)
        .field(Order::placed_at)
        .label("Placed")
}
```

How it offers the records depends on how many the user may pick from:

- up to ten: the browser's own select;
- up to 50: a select with search;
- more than 50: a select with search that asks the server for records as the user types, 20 at
  a time, and loads the next 20 as the list scrolls.

The records offered are the related resource's own: its scope narrows them, and they are
searched by its search and ordered as its table is. The picker above takes more settings:

- `.options(..)` narrows the records offered further, as a query of the related model.
- `.options_for(..)` narrows them by what another field of the form holds, such as an order's
  addresses by its customer: see
  [Options that fit another field](forms.md#options-that-fit-another-field).
- `.record_title(..)` names the records in this field (its list, its search, the read-only
  text), in place of the related resource's title.
- `.creatable(true)` puts a button in the field's box that opens the related resource's own
  create form over this one; once saved, the new record is picked, and the form keeps what it
  held. It shows to users whose policy lets them create such a record.
- `.editable(true)` puts a button beside it that changes the picked record in the related
  resource's own edit form; once saved, the picker shows its new title. It shows while the
  picked record is one the user may change.

Both buttons are off by default. A form's `.creatable_pickers(true)` and
`.editable_pickers(true)` switch them on for its pickers, and the panel's for every picker; the
nearest wins, so a field may also switch one off:

```rust
Panel::<User>::new()
    .form_columns(Columns::Three)
    .first_day(Weekday::Monday)
    .chip_values(3)
    .creatable_pickers(true)
    .editable_pickers(true)
```

Before a record is saved, every key a picker sent is checked against the records it offers, with
one query per picker. A key the user couldn't pick (crafted, or outside the scope) is an error at its field
("Choose one of the offered records."), and nothing is written. A user who doesn't see the
related resource gets the picked record's title as text and can't change it.

## Many-to-many in forms

A many-to-many named in `sync(..)` is a field of the form that picks many records. The input
struct holds the related keys in a field of the relation's name:

```rust
#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required, max_length(20))]
    pub sku: String,
    pub category: Category,
    pub status: Status,
    #[validate(min_value(0))]
    pub price_cents: i64,
    pub released_on: Option<Date>,
    pub sale_ends_at: Option<Timestamp>,
    #[fill(skip)]
    #[validate(max_items(10))]
    pub collections: Vec<i64>,
}

pub struct Products;

#[navis::resource(input = StoreProduct, sync(collections(join = Placement)))]
```

The field offers records as a picker does: boxes or a select with search, one that asks the
server above 50. Picked records show as chips; a field with more of them than the panel's
`chip_values` (two by default) shows that many and a "+N" button that shows the rest.

The record and its links are saved in one transaction: a link that fails takes the record's
changes back. New links get the join row's defaults. Links to records the user doesn't see, or
that the field's `.options(..)` leaves out, are kept as they are and aren't shown as picked, and
a key the field didn't offer is refused, as with a picker.

## Records written in the parent's form

A has-many named in `rows(..)` is a field of the form whose rows are its records: a quote and its
lines, saved with one button. The input struct holds them in a field of the relation's name, a
`Vec` of a struct of your own that fills the related model and has the record's key:

```rust
#[laravel::input(fills = QuoteLine)]
pub struct StoreLine {
    #[fill(skip)]
    pub id: Option<i64>,
    pub product_id: i64,
    #[validate(min_value(1))]
    pub quantity: i32,
    pub price_cents: i64,
    pub barcode: Option<String>,
}

#[laravel::input(fills = Quote)]
pub struct StoreQuote {
    #[validate(required, max_length(20))]
    pub number: String,
    #[fill(skip)]
    #[validate(required, max_items(50))]
    pub lines: Vec<StoreLine>,
}

pub struct Quotes;

#[navis::resource(input = StoreQuote, rows(lines(position = QuoteLine::position)))]
impl Resource for Quotes {
    type Model = Quote;

    fn form(form: Form<Quote>) -> Form<Quote> {
        form.field(Quote::number)
            .field(Quote::lines)
            .row(|line: RowForm<QuoteLine, StoreLine>| {
                line.field(QuoteLine::product)
                    .options(|products| products.filter(Product::status.eq(Status::Active)))
                    .field(QuoteLine::quantity)
                    .label("Qty")
                    .field(QuoteLine::price_cents)
                    .label("Price")
                    .money_minor(Currency::USD)
                    .field(QuoteLine::barcode)
            })
    }
}
```

The related model needs a resource, whose scope and policy the rows keep to (`const IN_MENU: bool =
false` keeps it out of the menu). The relation isn't in `relations(..)` too, and has no related list:
its records are written in one place. With `position = ..` the rows move up and down, and that
column, a whole number, keeps their order; without it they stand by key. `key = uuid` names the
row's field of the key when it isn't `id`, and `by = QuoteLine::quote` the relation back when the
related model has two.

`.row(..)` says what a row shows, with `.label(..)` and `.placeholder(..)` after a field; without it a
row shows every field of its struct it can draw. A row has the form's own controls:

- a line of text, a number, a box to tick, a select for an enum's value;
- a date, a time, or both, typed or picked in a calendar;
- an amount of money, with `.money(Currency::USD)` or `.money_minor(Currency::USD)`, typed and shown
  as money whatever the column keeps;
- a belongs-to the related resource lists, with `.options(..)` and `.record_title(..)`: a select, and
  when it offers more than 50 records a search, or without the script a page to choose one on. The
  search finds the records the user sees and the field offers, for a user who may save the row.

A row has no room for a text of several lines, a file or a list, and takes no `.helper(..)`,
`.creatable(..)` or `.options_for(..)`: the application stops at start and says so. A field the row
doesn't show keeps what its record has, so a new row must do without it: make it an `Option` or a
`Sometimes`, or the application stops at start too.

On save, in one transaction with the parent:

- A row with a key changes that record, one without creates one, and a record the form showed whose
  row didn't come back is deleted. A row nobody changed isn't written. A time keeps the seconds
  its box doesn't show, unless it is changed.
- A record the form didn't show stays: one added meanwhile, or outside the user's scope. A request
  that doesn't send the rows changes none of them: a script's, a table's
  [cell](tables.md#changing-a-value-in-the-table), a form that hides the field by
  `.visible_when(..)` or keeps it from the user by `.allowed(..)`. The input struct then gets the
  records as they are.
- The records are locked and read again first. A row whose record is gone, or was never this
  parent's, is an error at that row, and nothing is saved.
- The related resource's policy, or its `allowed`, is asked `create`, `update` or `delete` for each
  record that changes. A record the user may not change shows as text boxes they can't type in, one
  they may not delete has no button to remove it.

**The related resource's own `store` and `update` aren't called: they take another struct.** What
every write of a line must do goes into the model's hooks, which run; what this form does, such as a
total, into the parent's `store` and `update`, whose input holds every row the form sent. Its
`destroy` is called for each record removed, as by its delete button.

A row's rules are those of its struct, and what is wrong shows under its field. A `unique` rule has to
leave out the row's own record, whose key only the row knows, so it goes into the `rules` function of
the parent's struct:

```rust
impl ValidatesRequest for StoreQuote {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, _request: &Request, rules: Rules) -> laravel::Result<Rules> {
        Ok(self.lines.iter().enumerate().fold(rules, |rules, (at, line)| {
            let barcode = Rule::unique(QuoteLine::barcode).ignore(line.id);
            rules.field(format!("lines.{at}.barcode"), [barcode])
        }))
    }
}
```

[A copy](actions.md) of the record starts with copies of its rows. A record's page shows the rows as
a table, where the page names them, `.detail(Quote::lines)`, or is laid out as the form.

## Columns

A named belongs-to is a column. It shows the related record's title, or the related column
`.show(..)` names, shown as that column shows its values in its own table (an enum in words
with its colours, a moment on the panel's clock):

```rust
.column(Order::customer)
.show(Customer::name)
.searchable()
.sortable()
```

A cell leads to the related record's page when the user may read that record, else to its form
when they may change it.
`.searchable()` finds rows by the related resource's search, and `.sortable()`, which needs
`.show(..)`, sorts by the shown column. When the user doesn't see the related resource, or the
record is outside its scope, the cell says "Hidden".

A has-many or many-to-many column shows the related records' titles, three by default and then
"+N". A click on "+N", or Enter on it, shows all of them in the cell, and "Show less" hides
them again; it works without the script too:

```rust
.column(Product::collections)
.at_most(2)
```

`.without_expanding()` keeps the cell to one line and names the rest where the pointer rests:

```rust
.column(Collection::products)
.without_expanding()
```

Or a number about them, each a column of its own:

```rust
.column(Customer::orders)
.count()
.label("Orders")
.sortable()
.column(Customer::orders)
.sum(Order::total_cents)
.label("Spent")
.money_minor(Currency::USD)
.sortable()
.column(Customer::orders)
.max(Order::placed_at)
.label("Last order")
.since()
```

`.count()`, `.exists()`, `.sum(..)`, `.max(..)`, `.min(..)` and `.avg(..)` count only the related
records the user sees, and are formatted like any column (`.money_minor(..)`, `.since()`).
Counts and existence sort for every relation; a sum, largest, smallest or average sorts for a
has-many. A CSV download writes the values raw, and titles as a JSON list.

## Filters

A named relation is a filter:

```rust
.filter(Order::customer)
.filter(Order::lines)
```

- A belongs-to or many-to-many filter picks records (`?customer=3,7`) and keeps the rows that
  have any of them. It offers them as a picker does: boxes to tick, a select with search, one
  that asks the server above 50. Its chip names the records it is set to.
- A has-many filter asks whether a row has any related record: "Some" or "None".

After a filter of a has-many or many-to-many:

- `.presence()` makes a many-to-many's filter ask "Some" or "None" too;
- `.records()` makes a has-many's filter pick records, as a many-to-many's does;
- `.at_least()` asks for a number and keeps the rows with at least that many related records;
  `.debounce(..)` may follow it, as it follows a filter of text.

On a belongs-to's filter, which picks the one record a row leads to, they stop the application
at start.

```rust
.filter(Customer::orders)
.at_least()
.filter(Customer::lines)
.records()
```

Every filter counts only the related records the user sees.

## Related lists

`fn relations` names what shows under a record's form on its edit page, and under its values on
its own page:

```rust
fn relations(relations: Relations<Order>) -> Relations<Order> {
    relations.card(Order::customer).list(Order::lines).without_delete()
}
```

Without `fn relations`, the panel lists every has-many, has-one, through and many-to-many relation
named in the attribute, not those the form writes, in `sync(..)` and `rows(..)`.

A list is the related resource's own table, of this record's related records: its columns, tabs,
search, sorting, filters (also those that start set), pages, row and bulk actions and policy, without the column and filter
that lead back to this record. Its "Create …" button opens the related resource's form with this
record already filled in and locked. After `.list(..)`:

- `.without_create()` takes away the create button;
- `.without_edit()` stops the rows leading to their forms;
- `.without_delete()` takes away deleting;
- `.read_only()` does all of these, and also attaching and detaching; the rows still run the
  related resource's own actions;
- `.attachable()` and `.detachable()`, after a has-many's list, move existing records here and away:
  see [Attaching to a has-many](#attaching-to-a-has-many).

Each option follows the list it changes, right after its `.list(..)`: before any list, after a
card or after `.layout(..)` it doesn't compile, and the error says what fits. A list through
others creates nothing, so `.without_create()` on it stops the application at start (only the
attribute's `through = ..` tells it from a has-many).

`fn relations` keeps the signature `Relations<Order>`: `#[navis::resource]` adds the state the
chain ends on. A function of your own that adds lists takes the chain in any state:

```rust
fn order_lists<C: Cursor>(relations: Relations<Order, C>) -> Relations<Order, impl Complete> {
    relations.list(Order::lines).without_delete()
}
```

What a list takes away stays away on the record's page, dialog and form opened from its rows:
without delete they offer no Delete and no action with `.permission(Permission::Delete)`, and
read only they offer no Edit either. The panel refuses such a delete or save sent from there.

## The list's record in a handler

A handler opened from a related list may take the list's record, its parent, as an argument:
`Parent<Customer>`, or `Option<Parent<Customer>>` when it is opened from elsewhere too. The
resource's `create`, `store`, `edit`, `update` and `destroy` take it, and so does an action's
closure, of a row, of the selected rows or of a field:

```rust
async fn create(_cx: PageContext<User>, customer: Option<Parent<Customer>>) -> navis::Result<impl Serialize> {
    let number = customer.map(|customer| format!("{}-", customer.city));
    Ok(serde_json::json!({ "number": number }))
}
```

```rust
Action::new("Refund").run(
    async |cx: RecordContext<User, Order>, customer: Option<Parent<Customer>>| {
        let notice = match customer {
            Some(customer) => format!("{} refunded to {}", cx.record().number, customer.name),
            None => format!("{} refunded", cx.record().number),
        };
        Ok(Done::notice(notice))
    },
)
```

- The parent derefs to the record; `record()` and `into_record()` give it as a context does.
  `customer.lists(Customer::orders)` says whether the list was this relation's, as `fn relations`
  names it with `.list(Customer::orders)`: for a model listed under one parent twice.
- The panel reads it only for a handler that takes it, once, through the parent's resource: its
  `fn query`, and its policy's `view` or `update`, as the parent's own page and form read it. A
  new record joins only a record the user may change. The handler's own records, the one it is
  about or the selected ones, must be in that list.
- A record the user can't see is a 404, as is a list it doesn't have or a record outside it,
  and one the policy keeps from them a 403: never a parent quietly missing. Without a list,
  from the resource's own table, `Parent<Customer>` is a 404 and `Option<Parent<Customer>>`
  `None`.
- A page, a screen's blocks, a badge, `allowed` and `fn query` answer the same wherever they are
  opened from: a parent there doesn't compile. A handler that takes the parent of a list no resource shows stops the
  application at start.
- The rows of a related list, the pages and forms they open, and what those send name the list
  (`?via=customers/5/orders`), whatever it takes away; a `via` that leads nowhere shapes nothing
  on a page that takes no parent.

A list shows to users who may read the record on its page or change it, and see the related
resource; its buttons that add records to it, Create and Attach, only to those who may change
it. Each list also
has a page of its own, `/admin/related/orders/7/lines`, with breadcrumbs back to the record:
without the script, the list's search, sorting and pages lead there.

The lists sit in an area of their own under the form and its cards. A record with more than one
list shows them as tabs, each with the related resource's icon and how many records it holds.
Only the open tab's list is read and drawn; another is fetched the first time its tab opens. The
open tab is in the address (`?related=lines`), so a reload keeps it, and without the script a
tab is a link to the page with that tab open. To show every list one after another instead, each
under its heading, say so for a resource with `relations.layout(RelatedLayout::Stacked)`, or for
the whole panel:

```rust
Panel::<User>::new().related_layout(RelatedLayout::Stacked)
```

A list's "Attach" and "Create …" buttons sit in its table's toolbar, before the search.

## Many-to-many lists

A many-to-many named in `relations(..)` is a list that links and unlinks records:

```rust
fn relations(relations: Relations<Collection>) -> Relations<Collection> {
    relations
        .list(Collection::products)
        .join_toggle(Placement::featured, |featured| joined!(Placement { featured }))
}
```

- "Attach" opens a panel with a select of the records not linked yet; picking some and pressing
  its "Attach" links them.
- "Detach", on a row, on the selected rows or on [all that match](actions.md#the-selected-rows-and-all-that-match),
  unlinks them; the records stay.
- "Create …" creates a record and links it.
- `.join_toggle(..)` shows a boolean column of the join row as a switch in each row, under a
  column group headed by the record's label. `write` gives the join row's values for either
  state.
- `.without_attach()` and `.without_detach()` take the first two away.

These options follow a many-to-many's list only; after a has-many's list they don't compile
(it attaches when asked to, as below).
`.join_toggle(..)` takes a column of the join row the relation declares
(`BelongsToMany<Product, Placement>`), so another join row's doesn't compile either; the
attribute names that row too, `relations(products(join = Placement))`, or the application stops
at start.

Attaching, detaching and switching run in one transaction each, for users who may change the
record, and only with records the related resource lets them see. A relation's links are
managed in one place: a relation in `sync(..)` is a field of the form, and naming it in
`.list(..)` stops the application at start.

## Attaching to a has-many

A has-many's list attaches existing records, and detaches its own, when the resource asks for it:

```rust
fn relations(relations: Relations<Customer>) -> Relations<Customer> {
    relations.list(Customer::orders).attachable().detachable()
}
```

It looks and works as a many-to-many's: "Attach" with its select, "Detach" on a row and on the
selected rows. Both are off without being asked for, since a record has one parent here: attaching
an order to this customer takes it from the one it has. The panel says so and asks first, "It leaves
Casey's Boats."; a parent the user doesn't see isn't named. If the order has moved again by the time
the user answers, the question comes back with where it is then.

The record is saved as its own form would be, sent with that one change:

- The user needs the `update` of both policies, this record's and the related one's. A row they may
  not change has no "Detach", or a disabled one with the policy's reason.
- It goes through the related resource's input struct with all its rules, its `update` handler and
  the model's hooks. The handler gets this record when it takes `Option<Parent<Customer>>`.
- This record must be one the related form offers in its field (`.options(..)`), and what the
  record holds in a field that waits for that one (`.options_for(..)`) must still fit: an order going
  to one of Casey's addresses doesn't move to Ann until its address is changed in its form. Detached,
  it must hold nothing there.
- Only the column that ties it to this record is written, both columns of a morph-many's record, and
  `updated_at`.

Several records are attached or detached all or none, in one transaction that locks them first:
one that isn't offered, or has been moved or deleted meanwhile, or breaks a rule stops them all, and
a notice names it and says why.

`.detachable()` leaves a record with no parent, so the column must be an `Option` in the model and in
the related resource's input. The application stops at start when it isn't, when the related
resource has no form for a record or that form doesn't send the column, and for a list through
others, which no column of its records ties to this one. Who isn't allowed the field
(`.allowed(..)`) gets neither button.

## Morph relations

A morph-to leads to records of several models. Here a comment is on a collection or on a quote:

```rust
#[morph]
pub enum Commentable {
    Collection(Collection),
    Quote(Quote),
}

#[model]
pub struct Comment {
    pub id: i64,
    pub body: String,
    pub commentable_type: MorphType<Commentable>,
    pub commentable_id: i64,
    #[morph_to]
    pub commentable: MorphTo<Commentable>,
}
```

Its resource names it as any relation, and so do the resources of the models it leads to, each with
its `#[morph_many(Comment::commentable)]`:

```rust
#[laravel::input(fills = Comment)]
#[validate(anyone)]
pub struct StoreComment {
    #[validate(required)]
    pub body: String,
    pub commentable_type: MorphKind<MorphType<Commentable>>,
    pub commentable_id: i64,
}

pub struct Comments;

#[navis::resource(input = StoreComment, relations(commentable))]
impl Resource for Comments {
    type Model = Comment;

    fn table(table: Table<Comment>) -> Table<Comment> {
        table
            .column(Comment::body)
            .column(Comment::commentable)
            .label("On")
            .filter(Comment::commentable)
    }

    fn form(form: Form<Comment>) -> Form<Comment> {
        form.field(Comment::commentable).label("On").field(Comment::body)
    }
}
```

The framework has no `MorphType` among the types a form is validated into, so the input struct wraps
the column's type in `navis::MorphKind`. It reads only the names the enum lists. Columns that may be
empty are `MorphKind<Option<MorphType<Commentable>>>` and `Option<i64>`. The input has both columns
or neither: with one of them the application stops at start.

- The column shows what the record is and its title, "Quote · Q-1042", and leads where a
  belongs-to's does. Each kind's titles are read through its own resource, with its scope and
  policy. A record the user doesn't see, or of a model without a resource, is "Hidden", in a CSV
  download too. A record's page shows it with `.detail(Comment::commentable)`.
- A table made from the model shows it in place of the two columns that hold it.
- The filter picks kinds, `?commentable=collection,quote`, named as their resources are. It offers
  those the user sees and keeps the rows whose record they see.
- `.show(..)`, `.sortable()`, `.searchable()`, `.editable()`, `.count()` and
  `.group_rows_by(Comment::commentable)` don't compile: they need one model's column.

In a form it is one field: the kind, then a picker of that kind's records. Named or not, the two
columns are never two boxes; `.label(..)`, `.helper(..)`, `.allowed(..)`, `.visible_when(..)` and the
rest, given to the relation, cover both.

- The kinds are those whose resource the user sees, and the records those it offers them, as in a
  belongs-to's [picker](#pickers).
- Another kind brings its own records and clears the one picked: the same key under another kind is
  another record.
- A save checks both: a kind the user doesn't see, a record its resource doesn't offer and a kind
  without a record are errors at the field. An emptied kind empties both columns, which may be
  empty.
- What the user doesn't see is "Hidden" there, without its title, key or kind. Saved unchanged it
  stays; a kind the user sees may take its place. A copy starts without it.
- `.options(..)`, `.record_title(..)`, `.creatable(..)` and `.editable(..)` don't compile after it,
  and no field waits for it: they take one model. Narrow a kind in its resource's `query`. A row
  of `rows(..)` has no such field.

A morph-many is listed as a has-many is. Its list creates when the related input has both columns,
which the form shows as this record's title, and takes `.attachable()` and `.detachable()`; the
question before a record leaves another says what it leaves, "It leaves Quote · Q-1042."

## Cards

`.card(..)` shows the one record of a belongs-to or a has-one under the form, above the related
lists: the values of the related resource's table that the user shows, "View" when the user
may read that record and "Edit" when they may change it. Its first value leads where a click on
its row would: the record's page, else its form.
Without a record, the card says "None".

```rust
relations
    .card(Customer::last_purchase)
    .list(Customer::orders)
    .list(Customer::lines)
```

Cards come before the lists, and only for relations `fn relations` names. A card links to its
record's form, and `.without_edit()` or `.read_only()` takes that link away; a list's other
options don't compile after `.card(..)`, and neither does a card of a many-to-many.

## Relations through others

A has-many-through or has-one-through looks like a has-many or has-one to the panel, so the
attribute says which relation it goes through first:

```rust
#[navis::resource(
    input = StoreCustomer,
    relations(
        orders,
        lines(through = Customer::orders),
        last_purchase(through = Customer::orders)
    ),
    sync(wishlist)
)]
```

The panel only reads such a relation: its list neither creates nor deletes records (its rows
still lead to their pages or forms where the related policy allows), and it works as a card, a column of
titles or numbers, and a filter. A sum, largest, smallest or average of records through others
doesn't sort.

## Policies and scopes

Related records always go through their own resource:

- The related resource's `fn query` applies to every relation that leads to it: pickers, columns,
  numbers, filters, lists and cards see only the records it keeps. Here clerks don't see archived
  products, so no picker offers them and no column counts them:

  ```rust
  fn query(query: Builder<Product>, user: &User) -> Builder<Product> {
      if user.is_admin {
          query
      } else {
          query.filter(Product::status.ne(Status::Archived))
      }
  }
  ```

- A user who doesn't see the related resource (its policy's `view_any`) gets "Hidden" in its
  columns (sorting by one orders the table by its key instead), no filter for it, no list or
  card, and a picker's title as text.
- A related record's title leads to its page where the related policy's `view` allows that
  record, else to its form where `update` does. The edit buttons of pickers, lists and cards
  show only where `update` allows it. Create buttons follow `create`.
- Lists show where the record's own `view` or `update` allows it; creating, attaching and
  detaching follow its `update`.

## Without JavaScript

Every relation works without the script:

- A picker with more records than a select holds, a filter of many records and the attach panel
  show "Choose…", which opens a page to search and pick on. A form keeps what it held while the
  user picks, for up to an hour, and comes back with the record picked. Passwords, fields whose
  name says they hold a secret, a record's encrypted values and files aren't kept: they are typed
  or chosen again.
- A picker's create and edit buttons open the related form as a page; saving or cancelling it
  leads back to the form, which keeps what it held.
- Rows written in a form have up to three empty ones, dropped when left blank, and a box to remove
  each; they keep the order they have.
- A related list's tabs, search, sorting, filters and pages lead to the list's own page.
- Detaching without the script unlinks at once, without asking.
- Attaching a record that leaves another parent asks on a page of its own.

## Query counts

The panel reads related records in a fixed number of queries, however many rows a page has:

- A page's belongs-to columns read their records with one query per related resource.
- A page's morph-to columns read their records with one query per kind.
- A to-many column of titles reads them with one query and a count; each number (`.count()`,
  `.sum(..)` and the rest) is one query.
- A picker or a filter that offers records asks a count, then the records (up to 50) or only
  those picked; the address it asks as the user types reads one page in one query.
- Before a save, each picker's keys are checked with one query, and one more for a field that
  another's `.options_for(..)` or `.choices_for(..)` waits for and that picks a record.
- The edit page reads, besides the record, a count and a page for each list and one record for
  each card, with the queries of their own columns.
