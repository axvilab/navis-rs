//! What the commands write, kept as they write it: `tests/commands.rs` holds the commands to
//! these files, and `tests/commands_written.rs` compiles them and serves a panel with them.
#![allow(dead_code)]

use laravel::db::Transaction;

/// A table with a column of every common type.
pub async fn samples(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("samples", |table| {
            table.id();
            table.string("name").length(80);
            table.string("slug").unique();
            table.char("country").length(2);
            table.string("type").nullable();
            table.uuid("code").nullable().unique();
            table.text("body");
            table.long_text("notes").nullable();
            table.integer("count");
            table.big_integer("views").nullable();
            table.small_integer("rank");
            table.integer("stock").unsigned();
            table.float("ratio");
            table.double("weight").nullable();
            table.decimal("price", 10, 2);
            table.decimal("old_price", 10, 2).nullable();
            table.boolean("is_open").default(false);
            table.boolean("is_checked").nullable();
            table.enumeration("status", ["draft", "on sale"]).default("draft");
            table.json("labels").nullable();
            table.binary("photo").nullable();
            table.date("born_on").nullable();
            table.time("opens_at").nullable();
            table.timestamp("seen_at");
            table.date_time("meets_at").nullable();
            table.year("year");
            table.foreign_id("author_id").references("users");
            table.timestamps();
            table.soft_deletes();
        })
        .await
}
