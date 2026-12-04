mod support;

use laravel::config::database::ConnectionConfig;
use laravel::http::UploadedFile;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use navis::{Form, Resource};
use support::{Product, app, on_each_database};

/// A product form with a photo.
#[laravel::input(fills = Product)]
#[validate(anyone)]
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
        form.field(Product::photo).accept("image/*")
    }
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
        .assert_see("type=\"file\" name=\"photo\" id=\"nv-field-photo\" accept=\"image/*\"")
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

    // A saved one says where to go.
    app.post("/admin/products")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .form(FIELDS)
        .attach("photo", Attachment::fake_image("rope.png", 10, 10))
        .await
        .assert_header_contains("hx-location", "\"path\":\"/admin/products\"");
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

on_each_database! {
    a_file_field_takes_a_file_and_keeps_it => "navis_uploads_1",
    the_input_structs_rules_decide_what_is_kept => "navis_uploads_2",
    a_new_file_replaces_the_old_one => "navis_uploads_3",
    a_record_without_a_file_shows_the_drop_place => "navis_uploads_4",
    a_file_for_a_record_that_isnt_saved_is_deleted => "navis_uploads_5",
    a_page_form_with_a_file_is_sent_by_the_script => "navis_uploads_6",
}
