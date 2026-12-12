//! Every caption a developer writes is translated as the panel draws it: a page's title and
//! description, the headings, labels and descriptions of its blocks, a notice's title. Values
//! and free text are shown as they are written: they may be data.

mod support;

use laravel::testing::prelude::*;
use navis::block::{Button, Callout, Detail, Grid, Section, Stat, Steps, Text};
use navis::{Columns, Language, Notice, Page, PageContext, Resource, Screens};
use support::{Product, User, app_with, sqlite};

const TRANSLATIONS: &str = r#"{
    "Harbor report": "Звіт гавані",
    "How the harbor is doing": "Як справи в гавані",
    "All ships": "Усі кораблі",
    "Cargo": "Вантаж",
    "What came in": "Що прибуло",
    "Ships": "Кораблі",
    "Captain": "Капітан",
    "Docked": "Пришвартований",
    "Unloading": "Розвантаження",
    "Repairs": "Ремонт",
    "Storm ahead": "Попереду шторм",
    "Ship delayed": "Корабель затримується",
    "Storm in the bay": "Шторм у затоці",
    "Feature": "Рекомендувати",
    "Restock list": "Список поповнення",
    "Low stock": "Мало на складі"
}"#;

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn screens(screens: Screens<Product>) -> Screens<Product> {
        screens.list(|list| {
            list.header(Button::link("Restock list", "/admin/products"))
                .above(Callout::new("Low stock"))
        })
    }
}

/// A page whose captions are plain English keys, with values that happen to be keys too.
#[navis::page(slug = "harbor-report")]
async fn harbor_report(cx: PageContext<User>) -> navis::Result<Page> {
    Notice::new("Ship delayed").body("Storm in the bay").send();
    Ok(Page::new("Harbor report")
        .description("How the harbor is doing")
        .actions([Button::link("All ships", "/admin")])
        .add(
            Section::new("Cargo").description("What came in").add(
                Grid::new(Columns::Three)
                    .add(Stat::new("Ships", 3))
                    .add(Detail::new("Captain", "Feature"))
                    .add(Text::new("Feature")),
            ),
        )
        .add(Steps::new().step("Docked", "Unloading"))
        // Translated by hand as well: the panel's translation leaves it as it is.
        .add(Section::new(cx.text("Repairs")).add(Callout::new("Storm ahead"))))
}

fn uk(panel: navis::Panel<User>) -> navis::Panel<User> {
    panel.translations(Language::Uk, TRANSLATIONS)
}

#[tokio::test]
async fn a_pages_captions_are_translated() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), uk).await?;
    app.get("/admin/harbor-report")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("Звіт гавані")
        .assert_see("Як справи в гавані")
        .assert_see("Усі кораблі")
        .assert_see("Вантаж")
        .assert_see("Що прибуло")
        .assert_see("Кораблі")
        .assert_see("Капітан")
        .assert_see("Пришвартований")
        .assert_see("Розвантаження")
        .assert_see("Ремонт")
        .assert_see("Попереду шторм")
        .assert_dont_see("Harbor report")
        .assert_dont_see("All ships")
        .assert_dont_see("Captain")
        .assert_dont_see("Docked")
        .assert_dont_see("Repairs");
    Ok(())
}

#[tokio::test]
async fn values_and_free_text_are_not_translated() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), uk).await?;
    let page = app
        .get("/admin/harbor-report")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await;
    page.assert_ok();
    let html = page.text();
    // The detail's value and the text, both "Feature", a key of the translations.
    assert_eq!(html.matches("<span>Feature</span>").count(), 2, "{html}");
    assert!(!html.contains("Рекомендувати"), "{html}");
    Ok(())
}

#[tokio::test]
async fn a_notices_title_is_translated_and_its_body_is_not() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), uk).await?;
    app.get("/admin/harbor-report")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("\"title\":\"Корабель затримується\"")
        .assert_see("\"body\":\"Storm in the bay\"")
        .assert_dont_see("Шторм у затоці");
    Ok(())
}

#[tokio::test]
async fn the_blocks_of_a_resources_screen_are_translated() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), uk).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("Список поповнення")
        .assert_see("Мало на складі")
        .assert_dont_see("Restock list");
    Ok(())
}

#[tokio::test]
async fn in_english_the_captions_stay_as_written() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), uk).await?;
    app.get("/admin/harbor-report")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Harbor report")
        .assert_see("Captain")
        .assert_see("Repairs")
        .assert_dont_see("Звіт гавані");
    Ok(())
}
