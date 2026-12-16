use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("shipments", |table| {
            table.id();
            table.string("number").unique();
            table.foreign_id("supplier_id").constrained();
            table.string("status");
            table.string("port");
            table.integer("crates");
            table.big_integer("total_cents");
            table.date("sent_on").nullable();
            table.boolean("is_insured");
            table.text("notes").nullable();
            table.foreign_id("user_id").nullable().constrained();
            table.timestamps();
        })
        .await
}
