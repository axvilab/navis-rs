use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notes", |table| {
            table.id();
            table.text("body");
            table.string("about_type");
            table.big_integer("about_id");
            table.index(["about_type", "about_id"]);
            table.timestamps();
        })
        .await
}
