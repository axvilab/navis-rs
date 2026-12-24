use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("harbors", |table| {
            table.id();
            table.string("name");
        })
        .await?;
    tx.schema()
        .create("samples", |table| {
            table.id();
            table.string("name");
            table.text("notes").nullable();
            table.text("report").nullable();
            table.integer("quantity");
            table.big_integer("price_cents");
            table.date("made_on").nullable();
            table.time("opens_at").nullable();
            table.timestamp("checked_at").nullable();
            table.boolean("is_ready");
            table.string("kind");
            table.string("shade");
            table.string("way");
            table.json("marks");
            table.foreign_id("harbor_id").nullable().constrained();
            table.string("photo").nullable();
            table.json("tags");
            table.json("items");
            table.json("specs");
        })
        .await
}
