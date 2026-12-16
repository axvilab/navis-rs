---
title: Forms
order: 2
---

# Forms

A resource with an input struct has a form, generated from the struct: a field for each of its
fields, drawn by its type. `fn form` changes it. It draws the fields it names in the order it
names them; a field it doesn't name follows the field before it in the struct. Saving goes
through the struct, so its `#[validate]` rules decide what is kept, and their messages show
under the fields.

The examples on this page use the products of a shop; see [Relations](relations.md) for its
models.

```rust
fn form(form: Form<Product>) -> Form<Product> {
    form.columns(Columns::Two)
        .field(Product::name)
        .field(Product::sku)
        .suffix_action(Action::new("Generate a SKU").icon(Icon::WandSparkles).run_form(
            async |_product: Option<Product>, form: Values<Product>| {
                let Some(category) = form.text(Product::category) else {
                    return Ok(Filled::invalid(Product::category, "Choose a category first."));
                };
                let letters: String = category.chars().take(3).collect();
                Ok(Filled::set(Product::sku, format!("{}-001", letters.to_uppercase())))
            },
        ))
        .field(Product::category)
        .searchable()
        .field(Product::status)
        .section("Price and dates")
        .columns(Columns::Three)
        .field(Product::price_cents)
        .label("Price")
        .money_minor(Currency::USD)
        .field(Product::released_on)
        .label("Released")
        .field(Product::sale_ends_at)
        .label("Sale ends")
        .section("Where it shows")
        .field(Product::collections)
        .wide()
}
```

## Each option after its item

The methods that follow a field change that field, and those that follow `.section(..)` that
section; the form's settings, such as `.create_in(..)` or `.after_create(..)`, may come anywhere.
The form knows, as a type, which item its chain is on and what that field holds, so an option
that can't apply doesn't compile:

- before the first field, right after `.section(..)` or `.block(..)`, or after a setting, a
  field's option has no field to change;
- `.textarea()` and `.markdown()` take a field of text, `.money_minor(..)` one of whole numbers,
  `.money(..)` one of numbers or text, and `.accept(..)`, `.disk(..)` and `.directory(..)` a
  file field (see [Files](#files));
- `.radio()` and `.buttons()` take a field of one choice, `.checkboxes()` a list of them, and
  `.suggestions(..)` a field of text (see [Choices in sight](#choices-in-sight));
- `.options(..)` and `.record_title(..)` follow a belongs-to's or a many-to-many's field and take
  the model it leads to, and `.creatable(..)` and `.editable(..)` a belongs-to's;
- `.options_for(..)` follows the same fields and `.choices_for(..)` a field of one choice, and
  their closures take the other field's own type (see
  [Options that fit another field](#options-that-fit-another-field));
- `.description(..)` follows `.section(..)` or `.step(..)`, the line under its heading;
  `.columns(..)` comes before the first field, for the form, or right after `.section(..)` or
  `.fieldset(..)`, for it;
- a section starts with a field, so one at the form's end, or right before another, doesn't
  compile.

```text
error[E0277]: `i64` isn't text
   |     .field(Order::total_cents).textarea()
   |                                ^^^^^^^^ needs a column or field of text
```

What a type can't say is checked when the application starts. A field named by the model's
column is saved through the input struct, whose field may be of another type, so
`.markdown()`, `.money(..)` and `.money_minor(..)` are checked against it too; `.searchable()`
asks for an enum's values, which carry no mark of their own, as `.radio()`, `.buttons()` and
`.checkboxes()` do; and a field of another input
struct than the form saves through stops the application, naming both.

## Files

A file field is named through the input struct, whose field holds the upload, not through the
model, whose column holds the file's path. `#[derive(navis::Fields)]` on the input struct names
its fields:

```rust
#[laravel::input(fills = Manual)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreManual {
    pub title: String,
    #[fill(skip)]
    #[validate(max_kilobytes(8192))]
    pub file: Option<UploadedFile>,
}
```

```rust
form.field(StoreManual::file)
    .accept(FileKind::Pdf)
    .directory("manuals")
```

The resource names the field in `files(file)`. `.accept(..)` offers the kinds of file the
browser shows first; the input's rules decide what is kept. `.disk(..)` and `.directory(..)` say
where the files go: the `public` disk, in a directory named as the resource's address, by default.

## Columns

Fields lie on a grid of one to four columns, two by default. The nearest setting wins:

- the panel's, for every form:

  ```rust
  Panel::<User>::new()
      .form_columns(Columns::Three)
  ```

- a form's `.columns(..)`, before its first field;
- a section's `.columns(..)`, right after `.section(..)`, and a fieldset's, right after
  `.fieldset(..)`;
- a field's `.span(Columns::Two)` takes several columns of its section, and `.wide()`, or
  `.span(Span::Full)`, the whole row.

A field spanning more columns than its section has stops the application at start, and
`.columns(..)` after a field doesn't compile. The grid follows the form's own width, so a form in a dialog or a
drawer, or on a narrow window, has fewer columns: two below about 48rem, one below 30rem. The
forms of actions follow the same settings.

A block (see the pages guide) may sit among the fields, before the field named next, the whole
row wide unless it says otherwise:

```rust
form.field(Product::name)
    .block(Callout::new("Prices include tax"))
    .field(Product::price_cents)
```

## Tabs, steps and fieldsets

A long form splits into parts. Like `.section(..)`, each starts at the field named next and runs
to the next one of its kind or a larger one: a step holds tabs, a tab holds sections, a section
holds fieldsets. Fields before the first tab or step stand above them.

```rust
fn form(form: Form<Product>) -> Form<Product, impl Complete> {
    form.field(Product::name)
        .tab("General")
        .icon(Icon::FileText)
        .field(Product::sku)
        .field(Product::category)
        .tab("Pricing")
        .icon(Icon::Tag)
        .field(Product::status)
        .fieldset("Price")
        .columns(Columns::Two)
        .field(Product::price_cents)
        .field(Product::released_on)
        .section("Sale")
        .collapsed()
        .field(Product::sale_ends_at)
}
```

- `.tab(label)` shows one part at a time under a strip of tabs; `.icon(..)` follows it.
- `.step(label)` shows one part at a time with "Back" and "Next"; `.description(..)` and
  `.icon(..)` follow it. "Next" checks the fields of the steps so far, as the input struct's
  rules say, and saves nothing; a file is checked when the whole form is sent. The form for a
  record shows its steps as tabs, so any part can be changed, and the record's page does too.
- `.fieldset(legend)` boxes the fields after it, in its section or in the form's grid;
  `.columns(..)` right after it sets its own columns.
- A section folds with `.collapsible()`, starts folded with `.collapsed()`, and sets its
  heading beside its fields with `.aside()`.

```rust
fn form(form: Form<Product>) -> Form<Product, impl Complete> {
    form.step("Product")
        .description("What it is and how it is called.")
        .field(Product::name)
        .field(Product::sku)
        .field(Product::category)
        .step("Price")
        .field(Product::status)
        .field(Product::price_cents)
}
```

A part holds the fields named after it, up to the next part. A form sent with an error opens on
the first part with one, and a tab or a step counts its errors; a folded section with an error
opens. A tab sent back with the form stays open. Without the script every part shows, one after
another under its heading, and the form is sent once at the end.

An action's form and a page's `InputForm` take the same `.tab(..)`, `.step(..)`, `.fieldset(..)`
and the section's options; a record's page (`RecordView`) takes `.tab(..)` and `.fieldset(..)`.
Like a section, a part with nothing in it doesn't compile:

```text
error[E0277]: a tab starts with a field or a detail, but `.tab(..)` follows `OnTab`
   |     form.tab("Order").tab("Money").field(Order::total_cents)
   |                       ^^^ a tab, a section or a fieldset with nothing in it before it
```


## Dialogs and changes not saved

A form that opens in a dialog or a drawer (`.create_in(Place::Modal)`, `.edit_in(Place::Drawer)`)
closes on Escape, its close button, Cancel, or a click on the dimmed page beside it. Leaving a
form with changes not saved asks first: closing its dialog asks in the panel's own question,
whether to close without saving; a link in the panel, whether to leave; reloading the page or
closing the tab, in the browser's own words. Nothing asks when nothing changed, or once the
form is saved; a form sent back with what is wrong counts as changed. Without the script nothing
asks, and every form still works.

A form of a page (`InputForm`) asks too, as the panel says. Both are on by default. The nearest setting wins: a form's `.close_on_click_away(false)` and
`.warn_unsaved(false)`, an action's form's, or the panel's, for every form:

```rust
Panel::<User>::new().close_on_click_away(false).warn_unsaved(false)
```

## Fields checked as they are filled in

A form says what is wrong when it is sent. With `.precognitive(true)` it also says so field by
field, by the framework's Precognition:

```rust
fn form(form: Form<Order>) -> Form<Order, impl Complete> {
    form.precognitive(true).field(Order::number).field(Order::customer)
}
```

- A field is checked once the user leaves it changed, not while they first type in it. One that is
  already wrong is checked as they put it right, and the message goes. A field nobody changed isn't
  said to be missing before the form is sent.
- The input struct's rules are the same ones a save runs, for the fields asked about only:
  `unique(Product::sku, ignore = route("key"))` leaves the record's own value alone here too. In the
  [rows](relations.md#records-written-in-the-parents-form) of a list one cell is checked at a time.
- A rule may look at another field, such as an end date at its start, so the fields said to be wrong
  are checked again with each change.
- Files and passwords are checked when the form is sent, and so is everything without the script.

It is off by default: each check is a request, and a rule that asks the database asks it each time.
The nearest setting wins: the form's, an action's form's, a page's `InputForm`'s after its
`.run(..)`, or the panel's, for every form:

```rust
Panel::<User>::new().precognitive(true)
```

"Next" of a form in [steps](#tabs-steps-and-fieldsets) checks its steps either way.

## How its window looks

`.window(..)` dresses the dialog or drawer both forms open in: its width, a heading in place of
"Edit ..." and "New ...", a line under it, an icon.

```rust
fn form(form: Form<Product>) -> Form<Product> {
    form.create_in(Place::Modal)
        .edit_in(Place::Drawer)
        .window(
            Window::new()
                .description("What the shop shows of it.")
                .icon(Icon::Package)
                .width(Width::Wide)
                .sticky_footer(),
        )
}
```

- `:title` in its texts is the record's title, `:label` and `:plural` the resource's names. The
  form for a new record has no title yet: a text that names `:title` is left out there, and the
  form keeps its own heading.
- A form on a page of its own, as each is without the script, shows the heading, the description
  and the icon too, at the page's own width.
- `.sticky_footer()` keeps "Save changes" in view on that page while a long form scrolls, as it
  always is in a dialog, and on a phone above the keyboard.
- A form that opens over another one, to create a record for its picker, looks as its own
  resource says.
- `RecordView::window(..)` does the same for a record opened in a dialog or a drawer
  ([Record pages](record-pages.md#where-it-opens)), and `Action::window(..)` for an action's form
  ([Actions](actions.md#how-its-window-looks-and-where-it-opens)), which has the widths.

## Selects with search

A select of more than ten values, in a form or a filter, is a list with a search box drawn over
the browser's own select. `.searchable()` asks for it whatever the number of values. The
values show in words, with the icons and colours the table's column of the same name gives them.

A list of an enum's values (`Vec<Category>`) is boxes to tick up to seven values, and a select of
several with search above that or with `.searchable()`. Its picked values are chips; when there
are more than the panel's `chip_values` (two by default), the field shows that many and a "+N"
button that shows the rest. The select's list ticks the values picked and puts them first.

The browser's select stays in the page and is what the form sends, so the form works the same
without the script.

## Choices in sight

An enum's value is picked in a select. With few values, or when the user should see them all
before choosing, the field lays them out instead:

```rust
form.field(Product::status)
    .buttons()
    .field(Product::category)
    .radio()
```

`.buttons()` is a row of buttons with the chosen one pressed, for two to five short values; the
row wraps when it is too narrow, and the values have the icons the table's column of the same name
gives them. `.radio()` is a list of radio buttons, for longer labels. Both are the browser's own
radio buttons: the arrows move between them, the form sends the one chosen, and both work without
the script. An `Option` starts with "None", which leaves the field empty; a field that must be
chosen has nothing chosen in the form for a new record.

`.checkboxes()` ticks a list of an enum's values (`Vec<Category>`) in boxes however many the enum
has, where more than seven would be a select with search.

`.radio()` and `.buttons()` also lay out the fixed choices of a field kind that draws
`Control::select(..)`, named after `.kind(..)`. On a field with no fixed choices they stop the
application at start. Of `.searchable()` and these, the one named last holds.

## Suggestions and the first field

`.suggestions(..)` offers texts as the user types, in the browser's own list; any other text may
still be typed. `.autofocus()` starts the cursor in the field when the form opens, on its page or
in a dialog:

```rust
form.field(Customer::name)
    .autofocus()
    .field(Customer::city)
    .suggestions(["Odesa", "Gdansk", "Rotterdam"])
```

Suggestions go with a box of one line, not with `.textarea()` or `.markdown()`. One field of a
form takes the cursor; a second `.autofocus()` stops the application at start, naming both. A form
sent back with what is wrong leads to its first mistake instead, and a field not shown when the
form opens doesn't take the cursor.

All of these work the same on an action's form and a page's `InputForm`; what stops the
application at start there stops a page's form when the page is drawn.

## Dates and times

A date, a time of day or a moment is the browser's own box, with a button beside it that opens a
calendar: month and day names in the panel's language, the language's twelve- or 24-hour clock,
"Today" or "Now" on the panel's clock, and "Clear". The keyboard works in it: the arrows between
days, Page Up and Page Down for the month before and after, Enter to pick, Escape to close.

The week starts on the day the language's region starts it (Monday in Ukrainian, Sunday in US
English). The panel may set it for every language:

```rust
.first_day(Weekday::Monday)
```

A moment (`Timestamp`) is shown and typed on the panel's clock (its `.timezone(..)`) and saved
in UTC. Without the script the box is the browser's own and takes typing.

## Markdown

`.markdown()` edits text as Markdown: buttons above the box put marks around what is chosen
(bold, italic, a link, code; Ctrl+B, Ctrl+I, Ctrl+K, Ctrl+E) or before its lines (a heading, a
quote, lists), and Enter in a list starts the next item.

Three modes sit above the box: "Write", "Preview" and "Side by side". The panel draws the
preview, with tables, task lists and strikethrough, the same way the record's page shows the
text, and cleans it, so what people type never adds a script, a style, a handler or a field to
the page. Side by side puts the preview beside the text and draws it again once typing pauses
(after two seconds when the text is longer than 50,000 characters). It is offered on windows at
least as wide as a laptop's and not in a dialog; on a narrower window the field shows the text.
A form opens on the text, or side by side when that was the reader's last choice in this
browser. The preview is drawn at most 120 times a minute for each user.

Without the script the field is a plain box with a "Preview" button under it, which opens the
text as the panel draws it on a page of its own in a new tab; the form keeps what was typed.

## Money

`.money_minor(Currency::USD)` edits an amount held in cents (`.money(..)` for whole units). The
box shows the currency's code (`USD`) on the side the language writes it, and the amount with the
language's decimal separator; people may type it their own way (`1 234,50`, or `1,234` for a
thousand and more where the decimals follow a point), and the form reads it back in the
currency's own decimals.

## Encrypted columns

A field of a column of the framework's `Encrypted` type, such as `Encrypted<String>`, holds the
plain value: a save encrypts it again, and one that changes nothing writes nothing. Only the
forms of a user who may change the record show it: its own, a copy's and a row action's. A copy
made by a user who may not change the record starts with that field empty.

Everywhere else (a table, a record's page, a download, a record's title) the value shows as
`••••••••`, which says only that there is one. To show more of it, work it out yourself:

```rust
.computed("iban", |account: &Account| account.iban.chars().take(4).collect::<String>() + "…")
```

A value with several lines, such as a private key, needs `.textarea()`: a box of one line drops
the breaks. A column of plain text that the application encrypts itself is text to the panel: it
shows, and saves, what the column holds.

## Fields' actions

`.suffix_action(..)` and `.prefix_action(..)` put an action's button in a field's box. It runs
with the record (none in a new record's form) and what the form holds as typed, its `Values`:
`form.text(Product::name)` reads a field as the text typed, `form.get(Product::category)` as
the column's type (`Option<Category>`, `None` while the field is empty or holds what isn't one),
and `form.get(StoreProduct::note)` a field of the input struct. What it returns:

- `Filled::set(column, value)` fills a field, as the column's own type; nothing is saved;
- `Filled::invalid(column, message)` sends the form back with the message under that field, as a
  broken rule does, when the action can't run on what the form holds;
- `.and_notice(..)` adds a notice, and `Filled::notice(..)` is one alone.

A field's action is one given `.run_form(..)`; an action given `.run(..)` or `.run_many(..)`
doesn't compile in a field's box.

In the example above, the SKU generator asks for a category before it runs.

## Your own code when saving

The framework already has a place for most code that runs on a write. A rule that holds for
every write from anywhere, such as a slug made from the title or a locked record that can't
change, is a [model hook](https://docs.rs/laravel-rust/latest/laravel/model/trait.Hooks.html)
(`#[model(hooks)]`: `creating`, `updating`, `deleting`). A side effect, such as a mail, the
search index or an audit log, is a listener of the model's
[events](https://docs.rs/laravel-rust/latest/laravel/model/struct.Created.html) (`Created<Post>`,
`Updated<Post>`, `Deleted<Post>`). Navis writes through the model's builders, so hooks run and
events fire, after the save is committed. What depends on the request, such as the signed-in
user as the author, goes into the resource's own handlers, named as the framework's resource
controller's actions:

```rust
#[navis::resource(sync(tags))]
impl Resource for Posts {
    type Model = Post;

    async fn store(cx: PageContext<User>, input: &StorePost, create: CreateBuilder<Post>) -> navis::Result<Post> {
        create.set(Post::author_id, cx.user().id).await
    }

    async fn update(
        cx: RecordContext<User, Post>,
        input: &UpdatePost,
        update: UpdateBuilder<'_, Post>,
    ) -> navis::Result<()> {
        update.await
    }

    async fn destroy(cx: RecordContext<User, Post>, post: Post) -> navis::Result<()> {
        post.delete().await
    }
}
```

- Each is optional; without one Navis saves as before. `input = PostInput` still names one struct
  for both forms.
- The input struct is the one the handler takes, as a route handler's `Valid<StorePost>`: the
  form for a new record has the fields of `store`'s, the edit form those of `update`'s, and a
  field only one of them has shows only in its form. With `store` alone the edit form is
  `input = ..`'s, and without that there is no edit form. A field named in `files(..)`,
  `sync(..)` or `rows(..)` is a field of each.
- Navis checks the input by its rules, stores its files and fills the builder from it, then calls the handler; the links of `sync(..)` and the
  [rows](relations.md#records-written-in-the-parents-form) of `rows(..)` are written after it. All of it is one transaction: when the handler fails, nothing is saved and the files
  it stored are deleted again. `invalid!(title => "..")` in a handler shows under the field, as
  a rule's message does.
- A handler takes any extractor before what Navis prepared, as a page does, and exactly one
  context: `PageContext` for `store`, `RecordContext` for `update` and `destroy`, of the
  resource's own model (another doesn't compile). The context names the panel's type of user: a
  handler, `allowed` or `fn query` written for another stops the application at start. `store`'s
  builder is the framework's `CreateBuilder<Post>` or the model's own `PostCreate`, with a
  setter for each column; `update`'s is `UpdateBuilder<'_, Post>`.
- A password field left empty on the edit form isn't sent to the input, so a
  `Sometimes<String>` keeps the password. The edit form's record is the route parameter `key`:
  `unique(Post::slug, ignore = route("key"))`. That rule needs the parameter, which the address of
  a new record doesn't have, so one struct for both forms takes the rule in its `rules` function
  ([an example](commands.md#a-resource)).
- `destroy` is the delete button and bulk delete, called for each record, in a transaction. The
  files of a record that is gone after it are deleted; a record it keeps, such as one it only
  archives, keeps its files.

Who may do what is the resource's policy, `policy = PostPolicy`, or, without one, its own
`allowed`, over every operation, so a case left out doesn't compile:

```rust
async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Post>) -> bool {
    match operation {
        Operation::Update(post) | Operation::Delete(post) => post.author_id == cx.user().id,
        Operation::ViewAny | Operation::View(_) | Operation::Create => true,
    }
}
```

It hides the buttons a user may not use and refuses their routes with a 403. It answers `bool`, or
`laravel::auth::Access`, whose `Access::deny("Published posts stay")` shows the button
[disabled, with the reason](actions.md#shown-disabled-with-the-reason), or a `navis::Result` of
either when it asks something that may fail, such as a policy:
`cx.user().can(PostPolicy::publish, post).await`. A resource with both `policy` and `allowed`
doesn't compile.

## What a form starts with

A new record's form starts empty, and a record's form with the record. The resource's `create`
and `edit`, named as the framework's resource controller's actions, change that; each is
optional, in the resource's `impl` beside `store` and `update`:

```rust
async fn create(cx: PageContext<User>) -> navis::Result<impl Serialize> {
    Ok(serde_json::json!({ "status": "draft", "author_id": cx.user().id }))
}

async fn edit(cx: RecordContext<User, Post>) -> navis::Result<impl Serialize> {
    Ok(cx.into_record())
}
```

- What they answer fills the form's fields of the same names, as a page form's `.fill(..)`
  does: a model, an input struct, a map or `json!({ .. })`. A name the form has no field of is
  left out. A field the answer doesn't name starts as without the handler: empty on the new
  form, the record's value on the edit form; a name set to `null` empties its field.
- A date, a time or a moment may be written as text, as its type writes itself
  (`"2026-12-11T10:00:00Z"`); a moment shows on the panel's clock.
- Each takes any of the framework's extractors and exactly one context, as `store` and `update`
  do: `PageContext` for `create`, `RecordContext` for `edit`.
- They run whenever the form is drawn: on its page, in a dialog or a drawer, after "Create &
  create another", and when it comes back with what is wrong. What the user typed then wins over
  what they answer.

## Fields per form

A resource with one input struct, `input = PostInput`, draws both its forms from it. Four
methods say how a field differs between them:

```rust
form.field(Post::slug)
    .disabled_on_edit()
    .field(Post::author)
    .disabled()
    .field(Post::password)
    .only_on_create()
    .field(Post::notes)
    .only_on_edit()
```

- `.disabled_on_edit()`: filled in the form for a new record, then shown but not changed in the
  edit form: a slug, a SKU, an email that never changes.
- `.disabled()`: shown in both forms, with the record's value or what the form for a new record
  starts with, and never sent: a value only the application writes.
- `.only_on_create()` and `.only_on_edit()`: the field is in that form alone.

A field a form doesn't send isn't sent by the browser (a disabled field is drawn in a disabled
fieldset), and a value someone sends for it anyway is dropped before the input struct reads it,
so it can't be changed by hand. The input struct must therefore let it be left out, and the
panel checks that at start: a field a form doesn't send that its input requires stops the
application, naming it. In the edit form make it a `Sometimes`, which keeps the record's value;
an `Option` would write `None` over it.

```rust
#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostInput {
    #[validate(required)]
    pub title: String,
    #[validate(required)]
    pub slug: Sometimes<String>,
    pub author_id: Sometimes<Option<i64>>,
    pub password: Sometimes<Option<String>>,
    pub notes: Sometimes<Option<String>>,
}
```

With two input structs, `store`'s and `update`'s, a field only one of them has is in that form
alone already; `.disabled_on_edit()` then shows a field only `store`'s has in the edit form too,
disabled. A resource whose one input would give it both forms may go without either:
`actions.without_create()` or `actions.without_edit()` (see [Actions](actions.md)).

## Fields some users don't get

`.allowed(..)` after a field says who gets it, as after a table's
[column](tables.md#columns-some-users-dont-get):

```rust
form.field(Product::price_cents)
    .field(Product::cost_cents)
    .money_minor(Currency::USD)
    .allowed(|cx: &PageContext<User>| cx.user().is_admin)
```

Anyone else's form doesn't have the field, and neither does a record's page laid out as the form.
Its picker, its "Create ..." button and its actions answer as if there were no such field. What is
sent for it anyway is dropped before anything reads it.

- **A new record** is saved without it, so the input struct must let it be missing: an `Option` or
  a `Sometimes`, checked at start; a list is empty. A copy of a record starts without it too.
- **A record keeps its own value**, whatever the struct's type is: an `Option` isn't written empty,
  as it is for a field [a form doesn't send](#fields-per-form). The panel puts the record's value in
  the struct, so an `update` of your own reads the whole record; a `Sometimes` is left missing.
  Links of a many-to-many and files stay as they are.
- **The struct's rules** hold for that value as well. When it breaks one the record isn't saved, and
  the form says that a value the user can't see is wrong, without naming it. A rule of another field
  that compares itself with the hidden one answers by its value: leave such a rule out.
- **A field that waits for it** is gone with it, as it would tell the value: whether it shows, for
  [`.visible_when(..)`](#fields-shown-on-a-condition), or what it offers, for
  [`.options_for(..)` and `.choices_for(..)`](#options-that-fit-another-field). The record keeps both
  values, and the save doesn't compare them. A required field that offers what fits such a one must
  be one the struct may go without, too.
- **A related list** whose new records it would tie to the list's record doesn't create them for
  that user.

The rule is asked once a request. It doesn't hide the table's column of the same name, nor does the
column's rule hide the field: say it in both places, with one function.

## Fields shown on a condition

`.visible_when(..)` shows a field only while another holds a value: a box ticked, a choice made,
a word typed. Called again for the same other field, any of the values shows it:

```rust
form.field(Product::status)
    .field(Product::released_on)
    .visible_when(Product::status, Status::Active)
```

The field appears and goes as the other one changes. While hidden it isn't sent, and the server
checks the condition again on what came: a value sent for a hidden field anyway is dropped before
the input struct reads it, its files aren't stored, and its rules see nothing sent. So the input
struct must let the field be left out:

- a `Sometimes` keeps what the record has, and an `Option` writes it empty; a list or a map that
  is neither is written empty too;
- when the field is needed once shown, its rule names the same condition:

```rust
#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub status: Status,
    #[validate(required_if(status, "active"))]
    pub released_on: Sometimes<Option<Date>>,
}
```

A field that waits for a hidden one is hidden too. The other field may be in another tab or an
earlier step; a step's "Next" reads the condition as a save does. When the other field is shown
`.disabled()`, or isn't sent for a record, what the record has decides. Without the script the
fields follow the record, or what was sent when the form comes back with an error.

An action's form takes `.visible_when(..)` the same way, on fields of its own input struct.

## Options that fit another field

An order goes to one of its customer's addresses, a product's size depends on its category.
`.options_for(..)` narrows the records a relation's field offers by what another field holds, and
`.choices_for(..)` does the same for an enum's values:

```rust
form.field(Parcel::customer)
    .field(Parcel::address)
    .options_for(Parcel::customer, |addresses, customer: i64| {
        addresses.filter(Address::customer_id.eq(customer))
    })
    .field(Parcel::category)
    .field(Parcel::size)
    .choices_for(Parcel::category, |category: Category| category.sizes())
```

The closure takes the other field's value: the record's key when that is a belongs-to, else the
column's own type, without its `Option`. It isn't called while the other field is empty: then
nothing is offered, and the field says "Choose the customer first".

When the other field changes, the field offers what fits it now. A value that still fits stays;
one that doesn't is cleared, which the field says, also to a screen reader. The other field may
wait for one itself, such as a city for a region and the region for a country: a change of the
first goes down the chain. A field that is [hidden](#fields-shown-on-a-condition) holds nothing for the
one that waits for it; one shown `.disabled()` gives what the record has.

A save checks what was chosen against the other field's value as it was sent, whatever the page
showed: a value that doesn't fit is an error at its field, and nothing is written. The other
field's own value is checked first, so the closure never answers about a record the user may not
pick. A field left out of the request, as a `Sometimes` may be, is checked with the value its
record keeps. With `.options(..)` on the same field both narrow it. In a many-to-many's field the
links that don't fit the new value go with the save.

The application doesn't start when a field waits for itself or for one that comes after it in the
form, or when the other field is a belongs-to that holds another column than the related record's
key (`owner = ..`): name that one by its column, whose value the closure then takes.

An action's form takes `.choices_for(..)` on fields of its own input struct.

Without the script, a "Show the options" button beside the field sends the form and brings it back
with what fits and everything typed, but for files chosen before, which are chosen again.

## After saving

Once saved, a form goes back where it was opened from: the table, the record's page, a related
list. The panel may send every form to the record's own page or its edit form instead, and a
form may say otherwise for itself:

```rust
Panel::<User>::new().after_create(AfterSave::Edit).after_update(AfterSave::View)
```

```rust
fn form(form: Form<Post>) -> Form<Post> {
    form.after_create(AfterSave::View).after_update(AfterSave::Back)
}
```

`AfterSave::View` goes back, as `AfterSave::Back`, when the resource's records have no page of
their own or the user may not open this one, and `AfterSave::Edit` when the user may not change
it. A form in a dialog or a drawer opens that page in the window. A record created for another
form's picker is picked there, whatever the setting.

The form for a new record has a "Create & create another" button, which saves and opens the
form again, from `create` when the resource has it. A form takes it away with
`.without_create_another()`, and the panel, for every form, with
`Panel::<User>::new().without_create_another()`.

## Relations

A belongs-to's field is a picker of the related records, and a many-to-many's a field that picks
many: see [Relations](relations.md#pickers). A morph-to's picks a kind and one of its records: see
[Morph relations](relations.md#morph-relations).
