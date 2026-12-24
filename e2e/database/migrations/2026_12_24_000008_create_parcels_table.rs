use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("towns", |table| {
            table.id();
            table.string("name");
        })
        .await?;
    tx.schema()
        .create("parcels", |table| {
            table.id();
            table.string("code").unique();
            table.foreign_id("town_id").constrained();
        })
        .await?;
    tx.schema()
        .create("parcel_town", |table| {
            table.big_integer("parcel_id").index();
            table.big_integer("town_id").index();
        })
        .await
}
