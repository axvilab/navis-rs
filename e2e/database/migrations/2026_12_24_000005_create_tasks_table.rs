use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tasks", |table| {
            table.id();
            table.string("title");
            table.boolean("is_done");
            table.integer("position").nullable();
            table.foreign_id("harbor_id").constrained();
        })
        .await
}
