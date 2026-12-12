mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::http::client::Attachment;
use laravel::model::{BelongsToMany, create, join_row, model};
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use navis::{FileKind, Form, Resource};
use support::{Bundle, Product, app, on_each_database};

/// A product form with a photo.
#[laravel::input(fills = Product)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
    #[fill(skip)]
    #[validate(image, max_kilobytes(512))]
    pub photo: Option<UploadedFile>,
}

pub struct Products;

#[navis::resource(input = StoreProduct, files(photo))]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(StoreProduct::photo)
            .accept(FileKind::Image)
            .accept(FileKind::custom(".heic"))
    }
}

/// A bundle shows several photos.
#[laravel::input(fills = Bundle)]
#[validate(anyone)]
pub struct StoreBundle {
    pub name: String,
    #[fill(skip)]
    #[validate(max_items(3), each(image, max_kilobytes(512)))]
    pub photos: Vec<UploadedFile>,
}

pub struct Bundles;

#[navis::resource(input = StoreBundle, files(photos))]
impl Resource for Bundles {
    type Model = Bundle;
}

/// A product form whose file may be anything: what the panel keeps it as is all that stands
/// between an HTML page sent as a "manual" and the panel's own origin.
#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreManual {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
    #[fill(skip)]
    #[validate(max_kilobytes(512))]
    pub photo: Option<UploadedFile>,
}

pub struct Manuals;

#[navis::resource(input = StoreManual, files(photo))]
impl Resource for Manuals {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("manuals");
}

/// A kit with a photo and labels, whose join rows need who stamped them, which the form doesn't
/// say: linking a label fails, and the save with it.
#[model]
pub struct Kit {
    pub id: i64,
    pub name: String,
    pub photo: Option<String>,
    #[belongs_to_many]
    pub labels: BelongsToMany<Label, Stamp>,
}

#[model]
pub struct Label {
    pub id: i64,
    pub name: String,
}

#[join_row(table = "kit_label")]
pub struct Stamp {
    pub stamped_by: String,
}

#[laravel::input(fills = Kit)]
#[validate(anyone)]
pub struct StoreKit {
    pub name: String,
    #[fill(skip)]
    #[validate(image, max_kilobytes(512))]
    pub photo: Option<UploadedFile>,
    #[fill(skip)]
    pub labels: Vec<i64>,
}

pub struct Kits;

#[navis::resource(input = StoreKit, files(photo), sync(labels(join = Stamp)))]
impl Resource for Kits {
    type Model = Kit;
}

pub struct Labels;

#[navis::resource]
impl Resource for Labels {
    type Model = Label;
}

async fn photos_of(app: &Application, id: i64) -> laravel::Result<Vec<String>> {
    let bundle = app.scope(async || Bundle::find(id).await).await?.expect("the bundle");
    Ok(bundle.photos.map(|Json(paths)| paths).unwrap_or_default())
}

const FIELDS: [(&str, &str); 5] = [
    ("name", "Rope"),
    ("sku", "SKU-1"),
    ("price_cents", "100"),
    ("status", "active"),
    ("in_stock", "0"),
];

async fn photo_of(app: &Application, id: i64) -> laravel::Result<Option<String>> {
    Ok(app
        .scope(async || Product::find(id).await)
        .await?
        .expect("the product")
        .photo)
}

async fn a_file_field_takes_a_file_and_keeps_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let disk = app.scope(async || storage::fake("public")).await?;

    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("enctype=\"multipart/form-data\"")
        .assert_see("class=\"nv-upload-drop\"")
        .assert_see("type=\"file\" name=\"photo\" id=\"nv-field-photo\" accept=\"image/*,.heic\"")
        .assert_see("Drop a file here or");

    app.post("/admin/products")
        .acting_as(&admin)
        .form(FIELDS)
        .attach("photo", Attachment::fake_image("rope.png", 64, 48))
        .await
        .assert_redirect_to("/admin/products");
    let path = photo_of(&app, 1).await?.expect("a stored photo");
    // Kept under the name it was sent with, made safe, and a random part.
    assert!(path.starts_with("products/rope-") && path.ends_with(".png"), "{path}");
    app.scope(async || disk.assert_exists(&path).await).await;

    // The edit form shows it, with a way to open it and to remove it.
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<img class=\"nv-upload-thumb\" src=\"http://localhost/storage/")
        .assert_see(&format!("/storage/{path}\""))
        .assert_see("name=\"_remove[]\" value=\"photo\"")
        .assert_see("Drop a new file here or");
    Ok(())
}

async fn the_input_structs_rules_decide_what_is_kept(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let _disk = app.scope(async || storage::fake("public")).await?;
    app.post("/admin/products")
        .acting_as(&admin)
        .from("/admin/products/create")
        .form(FIELDS)
        .attach("photo", Attachment::fake("notes.pdf", 10))
        .await
        .assert_redirect_back_with_errors(&["photo"]);
    app.post("/admin/products")
        .acting_as(&admin)
        .from("/admin/products/create")
        .form(FIELDS)
        .attach(
            "photo",
            Attachment::fake_image("huge.png", 2000, 2000).named("huge.png"),
        )
        .await;
    app.assert_database_count("products", 0).await;

    // A file is optional here: no file, no photo.
    app.post("/admin/products")
        .acting_as(&admin)
        .form(FIELDS)
        .await
        .assert_redirect_to("/admin/products");
    assert_eq!(photo_of(&app, 1).await?, None);
    Ok(())
}

async fn a_new_file_replaces_the_old_one(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let disk = app.scope(async || storage::fake("public")).await?;
    app.post("/admin/products")
        .acting_as(&admin)
        .form(FIELDS)
        .attach("photo", Attachment::fake_image("one.png", 10, 10))
        .await;
    let first = photo_of(&app, 1).await?.expect("a photo");

    // Saving without a file keeps it.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .form(FIELDS)
        .await
        .assert_redirect_to("/admin/products");
    assert_eq!(photo_of(&app, 1).await?.as_deref(), Some(first.as_str()));
    app.scope(async || disk.assert_exists(&first).await).await;

    // A new file takes its place, and the old one is deleted.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .form(FIELDS)
        .attach("photo", Attachment::fake_image("two.png", 10, 10))
        .await
        .assert_redirect_to("/admin/products");
    let second = photo_of(&app, 1).await?.expect("a photo");
    assert_ne!(first, second);
    app.scope(async || disk.assert_exists(&second).await).await;
    app.scope(async || disk.assert_missing(&first).await).await;

    // Removing it clears the column and deletes the file.
    let mut fields = FIELDS.to_vec();
    fields.push(("_remove[]", "photo"));
    app.post("/admin/products/1")
        .acting_as(&admin)
        .form(fields)
        .await
        .assert_redirect_to("/admin/products");
    assert_eq!(photo_of(&app, 1).await?, None);
    app.scope(async || disk.assert_missing(&second).await).await;
    Ok(())
}

async fn a_file_for_a_record_that_isnt_saved_is_deleted(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let disk = app.scope(async || storage::fake("public")).await?;
    app.post("/admin/products")
        .acting_as(&admin)
        .form(FIELDS)
        .await
        .assert_redirect_to("/admin/products");

    // The same SKU again: the database refuses the record after its photo was stored.
    let response = app
        .post("/admin/products")
        .acting_as(&admin)
        .form(FIELDS)
        .attach("photo", Attachment::fake_image("lost.png", 10, 10))
        .await;
    assert!(response.status().is_server_error(), "{}", response.status());
    let files: Vec<String> = app.scope(async || disk.files("products").try_collect().await).await?;
    assert_eq!(files, Vec::<String>::new());

    // An update the database refuses keeps the old photo and deletes the new one.
    app.post("/admin/products")
        .acting_as(&admin)
        .form([
            ("name", "Net"),
            ("sku", "SKU-2"),
            ("price_cents", "100"),
            ("status", "active"),
            ("in_stock", "0"),
        ])
        .attach("photo", Attachment::fake_image("net.png", 10, 10))
        .await
        .assert_redirect_to("/admin/products");
    // A refused insert may have used up a key, so the record is found by its SKU.
    let net = app
        .scope(async || Product::query().filter(Product::sku.eq("SKU-2")).first().await)
        .await?
        .expect("the net");
    let kept = net.photo.clone().expect("a photo");
    let address = format!("/admin/products/{}", net.id);
    let response = app
        .post(&address)
        .acting_as(&admin)
        .form(FIELDS)
        .attach("photo", Attachment::fake_image("other.png", 10, 10))
        .await;
    assert!(response.status().is_server_error(), "{}", response.status());
    assert_eq!(photo_of(&app, net.id).await?.as_deref(), Some(kept.as_str()));
    let files: Vec<String> = app.scope(async || disk.files("products").try_collect().await).await?;
    assert_eq!(files, vec![kept]);
    Ok(())
}

async fn a_page_form_with_a_file_is_sent_by_the_script(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let _disk = app.scope(async || storage::fake("public")).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_see("id=\"nv-page-form\"")
        .assert_see("hx-post=\"/admin/products\" hx-target=\"this\" hx-select=\"#nv-page-form\"");

    // What is wrong comes back in place, as the page form alone would show it.
    let mut wrong = FIELDS.to_vec();
    wrong[0] = ("name", "");
    app.post("/admin/products")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .form(wrong)
        .attach("photo", Attachment::fake_image("rope.png", 10, 10))
        .await
        .assert_status(422)
        .assert_see("id=\"nv-page-form\"")
        .assert_see("id=\"nv-field-name-error\"");
    app.assert_database_count("products", 0).await;

    // A saved one says where to go, and that the table opens from its top, as a page the
    // browser opens does, not scrolled as far down as the form was.
    app.post("/admin/products")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .form(FIELDS)
        .attach("photo", Attachment::fake_image("rope.png", 10, 10))
        .await
        .assert_header_contains("hx-location", "\"path\":\"/admin/products\"")
        .assert_header_contains("hx-location", "\"swap\":\"morph:innerHTML show:window:top\"");
    app.assert_database_count("products", 1).await;
    Ok(())
}

async fn a_record_without_a_file_shows_the_drop_place(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        create!(Product {
            name: "Rope",
            sku: "SKU-1",
            price_cents: 100,
            status: "active"
        })
        .await
    })
    .await?;
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("data-upload-current")
        .assert_see("Drop a file here or");
    Ok(())
}

async fn a_field_of_several_files_adds_keeps_and_drops_them(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let disk = app.scope(async || storage::fake("public")).await?;
    // The other columns a bundle needs, as a hook would fill them.
    app.scope(async || {
        Bundle::create()
            .name("Kit")
            .tags(Json(Vec::new()))
            .finishes(Json(Vec::new()))
            .parts(Json(Vec::new()))
            .specs(Json(std::collections::BTreeMap::new()))
            .await
    })
    .await?;

    app.get("/admin/bundles/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("type=\"file\" name=\"photos[]\" id=\"nv-field-photos\" multiple")
        .assert_see("Drop files here or");

    app.post("/admin/bundles/1")
        .acting_as(&admin)
        .form([("name", "Kit")])
        .attach("photos[]", Attachment::fake_image("bow.png", 10, 10))
        .attach("photos[]", Attachment::fake_image("stern.png", 10, 10))
        .await
        .assert_redirect_to("/admin/bundles");
    let two = photos_of(&app, 1).await?;
    assert_eq!(two.len(), 2, "{two:?}");
    assert!(
        two[0].starts_with("bundles/bow-") && two[1].starts_with("bundles/stern-"),
        "{two:?}"
    );

    // The form shows them as cards that can each be removed.
    app.get("/admin/bundles/1/edit")
        .acting_as(&admin)
        .await
        .assert_see(&format!("name=\"_drop[]\" value=\"{}\"", two[0]))
        .assert_see(&format!("name=\"_drop[]\" value=\"{}\"", two[1]));

    // A new one joins them; one removed goes, from the record and from the disk.
    app.post("/admin/bundles/1")
        .acting_as(&admin)
        .form([("name", "Kit"), ("_drop[]", two[0].as_str())])
        .attach("photos[]", Attachment::fake_image("deck.png", 10, 10))
        .await
        .assert_redirect_to("/admin/bundles");
    let now = photos_of(&app, 1).await?;
    assert_eq!(now.len(), 2, "{now:?}");
    assert_eq!(now[0], two[1]);
    assert!(now[1].starts_with("bundles/deck-"), "{now:?}");
    app.scope(async || disk.assert_missing(&two[0]).await).await;

    // Saving without files keeps them; too many is refused.
    app.post("/admin/bundles/1")
        .acting_as(&admin)
        .form([("name", "Kit")])
        .await
        .assert_redirect_to("/admin/bundles");
    assert_eq!(photos_of(&app, 1).await?, now);
    app.post("/admin/bundles/1")
        .acting_as(&admin)
        .from("/admin/bundles/1/edit")
        .form([("name", "Kit")])
        .attach("photos[]", Attachment::fake_image("a.png", 10, 10))
        .attach("photos[]", Attachment::fake_image("b.png", 10, 10))
        .attach("photos[]", Attachment::fake_image("c.png", 10, 10))
        .attach("photos[]", Attachment::fake_image("d.png", 10, 10))
        .await
        .assert_redirect_back_with_errors(&["photos"]);
    assert_eq!(photos_of(&app, 1).await?, now);

    // Deleting the bundle deletes them all.
    app.post("/admin/bundles/actions/delete")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await;
    for path in &now {
        app.scope(async || disk.assert_missing(path).await).await;
    }
    Ok(())
}

async fn what_a_browser_would_run_is_kept_as_a_download(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let disk = app.scope(async || storage::fake("public")).await?;
    let sent = [
        ("page.html", "<!doctype html><html><script>alert(1)</script></html>"),
        (
            "logo.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"/>",
        ),
        (
            "page.xhtml",
            "<html xmlns=\"http://www.w3.org/1999/xhtml\"><script>alert(1)</script></html>",
        ),
        ("app.js", "alert(1)"),
        ("feed.xml", "<?xml version=\"1.0\"?><a/>"),
        ("prices.csv", "name,price\nrope,1"),
    ];
    for (id, (name, contents)) in (1..).zip(sent) {
        let mut fields = FIELDS.to_vec();
        let sku = format!("SKU-{id}");
        fields[1] = ("sku", sku.as_str());
        app.post("/admin/manuals")
            .acting_as(&admin)
            .form(fields)
            .attach("photo", Attachment::from_data(contents.to_owned(), name))
            .await
            .assert_redirect_to("/admin/manuals");
        let path = photo_of(&app, id).await?.expect("a stored file");
        app.scope(async || disk.assert_exists(&path).await).await;
        if name.ends_with(".csv") {
            assert!(path.ends_with(".csv"), "plain text keeps its extension: {path}");
        } else {
            assert!(path.ends_with(".bin"), "{name} is kept as {path}");
        }
    }
    Ok(())
}

/// A save that fails after the record was written, at its links, takes the record back, so the
/// file it pointed at stays and the new one goes.
async fn a_save_that_fails_keeps_the_old_file(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let disk = app.scope(async || storage::fake("public")).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("kits", |table| {
                    table.id();
                    table.string("name");
                    table.string("photo").nullable();
                })
                .await?;
            tx.schema()
                .create("labels", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("kit_label", |table| {
                    table.big_integer("kit_id");
                    table.big_integer("label_id");
                    table.string("stamped_by");
                })
                .await
        })
        .await?;
        create!(Label { name: "Urgent" }).await
    })
    .await?;
    app.post("/admin/kits")
        .acting_as(&admin)
        .form([("name", "Tools")])
        .attach("photo", Attachment::fake_image("one.png", 10, 10))
        .await
        .assert_redirect_to("/admin/kits");
    let photo = async || -> laravel::Result<Option<String>> {
        Ok(app.scope(async || Kit::find(1).await).await?.expect("the kit").photo)
    };
    let first = photo().await?.expect("a photo");
    let sent = app
        .post("/admin/kits/1")
        .acting_as(&admin)
        .form([("name", "Tools"), ("labels[]", "1")])
        .attach("photo", Attachment::fake_image("two.png", 10, 10))
        .await;
    assert!(sent.status().is_server_error(), "{}", sent.status());
    assert_eq!(photo().await?.as_deref(), Some(first.as_str()));
    app.scope(async || disk.assert_exists(&first).await).await;
    let kept: Vec<String> = app.scope(async || disk.files("kits").try_collect().await).await?;
    assert_eq!(kept, [first]);
    Ok(())
}

on_each_database! {
    what_a_browser_would_run_is_kept_as_a_download => "navis_uploads_8",
    a_field_of_several_files_adds_keeps_and_drops_them => "navis_uploads_7",
    a_file_field_takes_a_file_and_keeps_it => "navis_uploads_1",
    the_input_structs_rules_decide_what_is_kept => "navis_uploads_2",
    a_new_file_replaces_the_old_one => "navis_uploads_3",
    a_record_without_a_file_shows_the_drop_place => "navis_uploads_4",
    a_file_for_a_record_that_isnt_saved_is_deleted => "navis_uploads_5",
    a_page_form_with_a_file_is_sent_by_the_script => "navis_uploads_6",
    a_save_that_fails_keeps_the_old_file => "navis_uploads_9",
}
