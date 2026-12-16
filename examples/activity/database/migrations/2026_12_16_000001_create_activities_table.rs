use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("activities", |table| {
            table.id();
            table.string("what");
            table.string("by");
            table.string("subject_type").nullable();
            table.big_integer("subject_id").nullable();
            table.index(["subject_type", "subject_id"]);
        })
        .await
}
