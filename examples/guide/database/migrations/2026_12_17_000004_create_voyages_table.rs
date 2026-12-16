use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("voyages", |table| {
            table.id();
            table.string("name");
            table.string("port");
            table.text("cargo").nullable();
            table.text("report").nullable();
            table.integer("crew");
            table.double("distance");
            table.big_integer("freight_cents");
            table.date("departs_on");
            table.time("boards_at").nullable();
            table.timestamp("arrives_at").nullable();
            table.timestamps();
        })
        .await
}
