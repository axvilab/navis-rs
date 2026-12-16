use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("products", |table| {
            table.id();
            table.string("name");
            table.boolean("is_featured");
            table.string("category");
            table.string("origin").nullable();
            table.string("status");
            table.string("delivery");
            table.string("size").nullable();
            table.json("finishes");
            table.json("ships_to");
            table.timestamps();
        })
        .await
}
