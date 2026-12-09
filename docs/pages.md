# Pages of your own

A page of your own is an `async fn` that returns a [`Page`] built of blocks. There is no
template and no HTML: the panel wraps it in its layout, menu, breadcrumbs, theme and
Content-Security-Policy, and it works without JavaScript.

```rust
use navis::block::{Button, Grid, Section, Stat, Text, Trend};
use navis::{Color, Columns, Currency, Icon, Look, Page, PageContext, Space};

#[navis::page(icon = Icon::ChartColumn, group = "Sales", allowed = admins)]
async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
    let orders = Order::query().count().await?;
    Ok(Page::new(cx.text("Reports"))
        .description(cx.text("How the shop is doing"))
        .actions([Button::link(cx.text("All orders"), "/admin/orders").look(Look::Outline)])
        .add(
            Grid::new(Columns::Three)
                .gap(Space::Large)
                .add(
                    Stat::new(cx.text("Orders"), orders)
                        .trend(Trend::up("12%"))
                        .color(Color::Success),
                )
                .add(Stat::new(cx.text("Paid"), cx.money(2061.5, Currency::USD))),
        )
        .add(Section::new(cx.text("Low stock")).add(Text::new("Braided dock line — 0"))))
}

fn admins(user: &User) -> bool {
    user.is_admin
}
```

## The attribute

| Setting | What it does | Default |
|---|---|---|
| `slug = "reports"` | the page's address, `/admin/reports` | the function's name, `sales_report` → `sales-report` |
| `label = "Reports"` | its name in the menu, translated | the function's name, `Sales report` |
| `icon = Icon::ChartColumn` | its icon in the menu | a page |
| `group = "Sales"` | the menu group it is in, after that group's resources | no group |
| `sort = 2` | its order among the pages of its group | `0` |
| `allowed = admins` | `fn(&User) -> bool`: who sees it in the menu and may open it; anyone else gets a 403 | everyone who enters the panel |

The panel stops at start when a page shares its address with a resource or another page, or
when its `PageContext` is of another type of user than the panel's.

## The context

`cx.user()` is the signed-in user, `cx.lang()` their language, `cx.query("month")` a value of
the page's address, `cx.text("Reports")` a text in their language from your translations,
`cx.money(2061.5, Currency::USD)` and `cx.number(12480.0, 0)` amounts as their language writes
them. A condition is plain Rust: `if cx.user().is_admin { page = page.add(..) }`.

## The page

`Page::new(title)`, `.description(..)` under the title, `.actions([..])` at the end of its
header, `.add(block)` one under another, `.width(Width::Medium)` for its content's width.

## Blocks

Layout: `Section`, `Grid`, `Row`, `Card`. Content: `Heading`, `Text`, `Button`, `Badge`,
`Callout`, `EmptyState`, `Stat`. Each has its own options, and every block takes the same
settings:

| Setting | Takes |
|---|---|
| `padding`, `padding_x`, `padding_y`, `padding_top`, `padding_bottom`, `padding_start`, `padding_end` | a `Space`: `None`, `ExtraSmall`, `Small`, `Medium`, `Large`, `ExtraLarge`, or `Space::exact(Length::px(20))` |
| `margin` and the same sides | a `Space` |
| `width` | a `Width`: `Narrow`, `Medium`, `Wide`, `Full`, or a `Length` |
| `height` | a `Height`: `Small`, `Medium`, `Large`, or a `Length` |
| `span` | how many columns of its grid: `Span::Columns(2)`, `Span::Full` |
| `align` | `Align::Start`, `Center`, `End` |
| `visible_from`, `hidden_on` | a `Screen`: `Phone`, `Tablet`, `Laptop`, `Desktop`, `Wide` |
| `class` | a class of your own stylesheet, for what the settings don't cover |

Spaces follow the panel's spacing scale and the user's density; a grid stacks on a phone. The
text of a block is always escaped.
