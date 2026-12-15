//! Columns that show a stored picture or a colour: in a table, on a record's page, on a card, in
//! a related list and in a page's list of records, which all draw the same cell. What a column
//! holds is data: an address of another scheme is no picture, and only a colour goes into a style.

mod support;

use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::prelude::*;
use navis::block::RecordList;
use navis::{Empty, Form, Page, PageContext, RecordView, Relations, Resource, Table};
use support::{User, app, sqlite};

#[model]
pub struct Boat {
    pub id: i64,
    pub name: String,
    pub photo: Option<String>,
    pub album: Option<Json<Vec<String>>>,
    pub scan: Option<String>,
    pub paint: Option<String>,
    #[has_many]
    pub berths: HasMany<Berth>,
}

#[model]
pub struct Berth {
    pub id: i64,
    pub number: String,
    pub boat_id: i64,
    #[belongs_to]
    pub boat: BelongsTo<Boat>,
}

#[laravel::input(fills = Boat)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreBoat {
    #[validate(required)]
    pub name: String,
    #[fill(skip)]
    #[validate(image)]
    pub photo: Option<UploadedFile>,
    #[fill(skip)]
    #[validate(image)]
    pub scan: Option<UploadedFile>,
    pub paint: Option<String>,
}

pub struct Boats;

#[navis::resource(input = StoreBoat, files(photo, scan), relations(berths))]
impl Resource for Boats {
    type Model = Boat;

    fn table(table: Table<Boat>) -> Table<Boat> {
        table
            .column(Boat::photo)
            .image()
            .round()
            .column(Boat::name)
            .column(Boat::album)
            .image()
            .column(Boat::scan)
            .image()
            .placeholder("Not scanned")
            .column(Boat::paint)
            .swatch()
            .export_csv()
    }

    fn form(form: Form<Boat>) -> Form<Boat> {
        form.field(StoreBoat::scan).disk("local")
    }

    fn view(view: RecordView<Boat>) -> RecordView<Boat> {
        view.empty(Empty::Hide)
            .detail(Boat::photo)
            .image()
            .detail(Boat::scan)
            .detail(Boat::album)
            .detail(Boat::paint)
    }

    fn relations(relations: Relations<Boat>) -> Relations<Boat> {
        relations.list(Boat::berths)
    }
}

pub struct Berths;

#[navis::resource(relations(boat))]
impl Resource for Berths {
    type Model = Berth;

    fn table(table: Table<Berth>) -> Table<Berth> {
        table
            .column(Berth::number)
            .column(Berth::boat)
            .show(Boat::scan)
            .image()
            .round()
            .computed("plan", |berth: &Berth| format!("plans/{}.png", berth.number))
            .image()
            .disk("local")
    }

    fn relations(relations: Relations<Berth>) -> Relations<Berth> {
        relations.card(Berth::boat)
    }
}

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Harbour").add(RecordList::<Boats>::new().columns((Boat::paint, Boat::photo))))
}

/// The tables, and the boats `boats` gives: a name, a photo, an album, a scan and a paint.
type Painted<'a> = (
    &'a str,
    Option<&'a str>,
    Option<Vec<&'a str>>,
    Option<&'a str>,
    Option<&'a str>,
);

async fn harbour(app: &Application, boats: Vec<Painted<'_>>) -> laravel::Result<()> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("boats", |table| {
                    table.id();
                    table.string("name");
                    table.string("photo").nullable();
                    table.json("album").nullable();
                    table.string("scan").nullable();
                    table.string("paint").nullable();
                })
                .await?;
            tx.schema()
                .create("berths", |table| {
                    table.id();
                    table.string("number");
                    table.big_integer("boat_id");
                })
                .await
        })
        .await?;
        for (name, photo, album, scan, paint) in boats {
            let boat = create!(Boat {
                name,
                photo: photo.map(str::to_owned),
                album: album.map(|paths| Json(paths.into_iter().map(str::to_owned).collect::<Vec<_>>())),
                scan: scan.map(str::to_owned),
                paint: paint.map(str::to_owned),
            })
            .await?;
            create!(Berth {
                number: "A-1",
                boat_id: boat.id,
            })
            .await?;
        }
        Ok(())
    })
    .await
}

const PHOTO: &str = "<span class=\"nv-picture\" data-round><img src=\"http://localhost/storage/boats/gull.png\" \
                     alt=\"Gull\" loading=\"lazy\" decoding=\"async\"></span>";
const NO_PICTURE: &str = "<span class=\"nv-visually-hidden\">No picture</span>";

#[tokio::test]
async fn a_column_shows_stored_pictures() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(
        &app,
        vec![
            (
                "Gull",
                Some("boats/gull.png"),
                Some(vec!["a.png", "b.png", "c.png"]),
                Some("scans/1.png"),
                None,
            ),
            ("Tern", None, Some(vec![]), None, None),
        ],
    )
    .await?;
    let page = app.get("/admin/boats").acting_as(&admin).await;
    page.assert_ok()
        .assert_see(PHOTO)
        // The first of several, and how many more.
        .assert_see("<img src=\"http://localhost/storage/a.png\"")
        .assert_see("<span class=\"nv-cell-more\">+2</span>")
        .assert_dont_see("b.png")
        // The form keeps scans on a private disk: the framework signs their address.
        .assert_see("<img src=\"http://localhost/storage/private/local/scans/1.png?")
        .assert_see("signature=")
        // Nothing kept: an empty tile, or the column's own words.
        .assert_see("Not scanned");
    let text = page.text();
    assert_eq!(text.matches(NO_PICTURE).count(), 2, "Tern's photo and album");
    // On a phone the name heads the card, not the picture before it.
    let head = text.split(" data-first").nth(1).expect("a first column");
    assert!(
        head.trim_start_matches(['>', ' ', '\n']).contains("Gull"),
        "{head:.200}"
    );
    assert!(text.contains("<td data-col=\"name\" data-align=\"start\" data-label=\"Name\" data-first>"));
    Ok(())
}

#[tokio::test]
async fn every_list_of_records_draws_them() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(
        &app,
        vec![("Gull", Some("boats/gull.png"), None, Some("scans/1.png"), Some("#Fc3"))],
    )
    .await?;
    let dot = "style=\"--nv-swatch: #Fc3\"";
    // The page's own list of records, and the card of a berth's boat.
    for path in ["/admin", "/admin/berths/1"] {
        app.get(path)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see(PHOTO)
            .assert_see(dot);
    }
    // A belongs-to's column shows the related record's picture, from the disk its own resource
    // keeps it on, named by that record.
    app.get("/admin/berths")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(
            "<span class=\"nv-picture\" data-round><img src=\"http://localhost/storage/private/local/scans/1.png?",
        )
        .assert_see("alt=\"Gull\"");
    // A related list, whose column names its disk.
    app.get("/admin/boats/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<img src=\"http://localhost/storage/private/local/plans/A-1.png?");
    Ok(())
}

#[tokio::test]
async fn a_record_page_shows_the_cell_where_it_names_a_kind() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(
        &app,
        vec![
            (
                "Gull",
                Some("boats/gull.png"),
                None,
                Some("scans/1.png"),
                Some("#0a0B0c"),
            ),
            ("Tern", None, Some(vec![]), None, None),
        ],
    )
    .await?;
    app.get("/admin/boats/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        // `.image()` on the detail is the picture as a cell shows it, not round here.
        .assert_see("<span class=\"nv-picture\"><img src=\"http://localhost/storage/boats/gull.png\"")
        // Without it the form's file field decides: its name, as its disk is private.
        .assert_see("<span>1.png</span>")
        .assert_see("<span class=\"nv-swatch-text\">#0a0B0c</span>");
    // An empty list of pictures is an empty value, which the page leaves out.
    app.get("/admin/boats/2")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("<dt>Album")
        .assert_dont_see(NO_PICTURE);
    Ok(())
}

#[tokio::test]
async fn only_a_web_address_or_a_stored_path_is_a_picture() -> laravel::Result<()> {
    for (value, address) in [
        ("https://img.example.com/a.png", Some("https://img.example.com/a.png")),
        ("HTTP://img.example.com/a.png", Some("HTTP://img.example.com/a.png")),
        (
            "a b\"><script>.png",
            Some("http://localhost/storage/a%20b%22%3E%3Cscript%3E.png"),
        ),
        ("javascript:alert(1)", None),
        (" javascript:alert(1)", None),
        ("data:image/svg+xml,<svg/>", None),
        ("file:///etc/passwd", None),
        ("//img.example.com/a.png", None),
        ("../../.env", None),
    ] {
        let (app, admin, _) = app(sqlite()).await?;
        harbour(&app, vec![("Gull", Some(value), Some(vec!["a.png"]), None, None)]).await?;
        let page = app.get("/admin/boats").acting_as(&admin).await;
        page.assert_ok();
        let text = page.text();
        let cell = text
            .split("<td data-col=\"photo\"")
            .nth(1)
            .and_then(|rest| rest.split("</td>").next())
            .expect("the photo's cell");
        match address {
            Some(address) => {
                let shown = cell.replace("&#x2f;", "/");
                assert!(shown.contains(&format!("<img src=\"{address}\"")), "{value}: {cell}");
            }
            None => {
                assert!(!cell.contains("<img") && cell.contains(NO_PICTURE), "{value}: {cell}");
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn only_a_colour_goes_into_a_style() -> laravel::Result<()> {
    for (value, is_color) in [
        ("#fff", true),
        ("#1F7a4d", true),
        ("#ffff", false),
        ("#12345g", false),
        ("fff", false),
        ("red", false),
        ("#fff;background:url(//x)", false),
        ("#\u{661}\u{662}\u{663}", false),
    ] {
        let (app, admin, _) = app(sqlite()).await?;
        harbour(&app, vec![("Gull", None, None, None, Some(value))]).await?;
        let page = app.get("/admin/boats").acting_as(&admin).await;
        page.assert_ok();
        if is_color {
            // Never by colour alone: the value is there to read and under the pointer.
            page.assert_see(&format!("<span class=\"nv-swatch\" title=\"{value}\">"))
                .assert_see(&format!("style=\"--nv-swatch: {value}\" aria-hidden=\"true\""))
                .assert_see(&format!("<span class=\"nv-swatch-text\">{value}</span>"));
        } else {
            page.assert_dont_see("--nv-swatch")
                .assert_see("<span class=\"nv-cell-text\"");
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_download_holds_the_path_and_the_colour() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    harbour(
        &app,
        vec![(
            "Gull",
            Some("boats/gull.png"),
            Some(vec!["a.png", "b.png"]),
            None,
            Some("#fc3820"),
        )],
    )
    .await?;
    let file = app.get("/admin/boats/export").acting_as(&admin).await;
    file.assert_ok();
    let text = file.text();
    assert!(
        text.contains("boats/gull.png,Gull,\"[\"\"a.png\"\",\"\"b.png\"\"]\",,#fc3820"),
        "{text}"
    );
    Ok(())
}
