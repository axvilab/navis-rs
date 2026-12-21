mod support;

use std::time::Duration;

use laravel::testing::prelude::*;
use laravel::view::View;
use navis::block::{Badge, Bar, Block, Code, CodeLanguage, HtmlPreview, JsonView, Waterfall};
use navis::{Color, Height};
use support::{app_routed, sqlite};

fn waterfall() -> Block {
    Waterfall::new(Duration::from_secs(2))
        .bar(Bar::new("Read the file", Duration::ZERO, Duration::from_millis(500)).selected())
        .bar(
            Bar::new("Insert rows", Duration::from_millis(500), Duration::from_millis(1250))
                .depth(1)
                .color(Color::Success)
                .link("/admin/imports/7")
                .badge(Badge::new("×48"))
                .note("insert into orders <values>"),
        )
        .bar(Bar::new(
            "GET /api/orders?page=<2>&sort=id",
            Duration::from_millis(1750),
            Duration::from_millis(250),
        ))
        .into()
}

async fn waterfall_page() -> laravel::Result<View> {
    Ok(view(
        "navis::partials.block",
        serde_json::json!({ "node": waterfall() }),
    ))
}

#[tokio::test]
async fn a_waterfall_says_its_times_and_places_its_bars() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/waterfall", waterfall_page);
        },
    )
    .await?;
    app.get("/waterfall")
        .await
        .assert_ok()
        .assert_see("<ol class=\"nv-waterfall-rows\">")
        .assert_see("style=\"--nv-depth: 0; --nv-bar-start: 0.00%; --nv-bar-width: 25.00%;\"")
        .assert_see("style=\"--nv-depth: 1; --nv-bar-start: 25.00%; --nv-bar-width: 62.50%;\"")
        .assert_see("<span class=\"nv-waterfall-took\">1.25 s</span>")
        .assert_see("<span class=\"nv-waterfall-start\">from 500 ms</span>")
        .assert_see("<a class=\"nv-cell-link\" href=\"/admin/imports/7\">Insert rows</a>")
        // The bar picked stands out, and is the current one to a screen reader.
        .assert_see("<li class=\"nv-waterfall-row is-selected\" style=\"--nv-depth: 0; --nv-bar-start: 0.00%; --nv-bar-width: 25.00%;\" aria-current=\"true\">")
        .assert_see("<li class=\"nv-waterfall-row\" style=\"--nv-depth: 1;")
        .assert_see("×48")
        .assert_see("insert into orders &lt;values&gt;")
        .assert_see("data-color=\"success\"")
        // A bar without a colour of its own is informational, never the panel's accent.
        .assert_see("data-color=\"info\"")
        .assert_dont_see("data-color=\"primary\"")
        .assert_see("aria-hidden=\"true\"><span class=\"nv-waterfall-mark\" style=\"--nv-mark-at: 0%;\">0 ms</span>")
        .assert_see("2 s</span>")
        // A long name breaks after the parts of an address, never inside what was typed, and
        // keeps the whole of it as its tooltip; so does the note.
        .assert_see("<span class=\"nv-waterfall-label\" title=\"GET /api/orders?page=&lt;2&gt;&amp;sort=id\">GET /<wbr>api/<wbr>orders?<wbr>page=&lt;2&gt;&amp;<wbr>sort=id</span>")
        .assert_see("<span class=\"nv-waterfall-note\" title=\"insert into orders &lt;values&gt;\">");
    Ok(())
}

async fn code_page() -> laravel::Result<View> {
    let code = Code::new("select * from orders where note = '<b>' -- late")
        .language(CodeLanguage::Sql)
        .copyable()
        .height(Height::Small);
    let plain = Code::new("just <text>");
    let node: Block = vec![Block::from(code), Block::from(plain)].into();
    Ok(view("navis::partials.block", serde_json::json!({ "node": node })))
}

#[tokio::test]
async fn code_is_coloured_by_its_language_and_escaped() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/code", code_page);
        },
    )
    .await?;
    app.get("/code")
        .await
        .assert_ok()
        .assert_see("<span class=\"nv-code-language\">SQL</span>")
        .assert_see("<span class=\"nv-code-keyword\">select</span> * <span class=\"nv-code-keyword\">from</span>")
        .assert_see("<span class=\"nv-code-string\">&#039;&lt;b&gt;&#039;</span>")
        .assert_see("<span class=\"nv-code-comment\">-- late</span>")
        .assert_see("class=\"nv-copy\" data-copy=\"select * from orders where note = &#039;&lt;b&gt;&#039; -- late\"")
        .assert_see("style=\"height: 8rem;\"")
        .assert_see("<pre class=\"nv-code-box\" tabindex=\"0\"><code>just &lt;text&gt;</code></pre>");
    Ok(())
}

async fn json_page() -> laravel::Result<View> {
    let payload = serde_json::json!({
        "order": "A-1042",
        "paid": true,
        "lines": [{ "sku": "<rope>", "qty": 2 }],
        "tags": [],
    });
    Ok(view(
        "navis::partials.block",
        serde_json::json!({ "node": Block::from(JsonView::new(&payload).folded_from(1)) }),
    ))
}

#[tokio::test]
async fn json_folds_on_details_from_the_depth_asked() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/json", json_page);
        },
    )
    .await?;
    let page = app.get("/json").await;
    page.assert_ok()
        .assert_see("<details class=\"nv-json-node\" open>")
        .assert_see("<details class=\"nv-json-node\">")
        .assert_see("<span class=\"nv-json-key\">order</span>")
        .assert_see("<span class=\"nv-json-string\">&quot;A-1042&quot;</span>")
        .assert_see("<span class=\"nv-json-boolean\">true</span>")
        .assert_see("&quot;&lt;rope&gt;&quot;")
        .assert_see("One item")
        .assert_see("<span class=\"nv-json-mark\">[]</span>");
    Ok(())
}

async fn preview_page() -> laravel::Result<View> {
    let previews: Block = vec![
        Block::from(HtmlPreview::new(
            "<p onclick=\"x()\">Hi \"there\"</p><img src=\"https://t.example/p.gif\">",
        )),
        Block::from(HtmlPreview::new("<p>Pictures</p>").load_images()),
    ]
    .into();
    Ok(view("navis::partials.block", serde_json::json!({ "node": previews })))
}

#[tokio::test]
async fn html_is_previewed_in_a_closed_frame() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/preview", preview_page);
        },
    )
    .await?;
    let page = app.get("/preview").await;
    page.assert_ok()
        .assert_see("sandbox=\"allow-popups allow-popups-to-escape-sandbox\" referrerpolicy=\"no-referrer\"")
        .assert_see("srcdoc=\"&lt;!DOCTYPE html&gt;")
        .assert_see("img-src data:; font-src data:")
        .assert_see("img-src data: https:;")
        .assert_see("&lt;p onclick=&quot;x()&quot;&gt;Hi &quot;there&quot;&lt;/p&gt;")
        .assert_dont_see("allow-scripts")
        .assert_dont_see("allow-same-origin")
        .assert_dont_see("allow-forms");
    Ok(())
}
