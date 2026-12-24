use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("trips", |table| {
            table.id();
            table.string("name");
            table.foreign_id("harbor_id").constrained();
            table.foreign_id("task_id").nullable().constrained();
            table.string("boat");
            table.string("engine");
            table.boolean("is_long");
            table.integer("nights").nullable();
            table.json("gallery").nullable();
        })
        .await?;
    tx.schema()
        .create("harbor_trip", |table| {
            table.big_integer("harbor_id").index();
            table.big_integer("trip_id").index();
        })
        .await
}
