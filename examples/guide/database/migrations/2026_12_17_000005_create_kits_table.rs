use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("kits", |table| {
            table.id();
            table.string("name");
            table.foreign_id("supplier_id").constrained();
            table.string("photo").nullable();
            table.json("gallery").nullable();
            table.json("tags");
            table.json("contents");
            table.json("specs");
            table.timestamps();
        })
        .await
}
