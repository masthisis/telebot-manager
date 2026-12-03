use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("broadcasts", |table| {
            table.id();
            table.foreign_id("bot_id").constrained().cascade_on_delete();
            table.text("text");
            table.string("status");
            table.integer("total_recipients").default(0);
            table.timestamps();

            table.index(["bot_id", "status"]);
        })
        .await?;

    tx.schema()
        .create("broadcast_recipients", |table| {
            table.id();
            table
                .foreign_id("broadcast_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("subscriber_id")
                .references("subscribers")
                .cascade_on_delete();
            table.string("status").default("pending");
            table.big_integer("message_id").nullable();
            table.timestamps();

            // A subscriber is addressed at most once per broadcast.
            table.unique(["broadcast_id", "subscriber_id"]);
            // The deletion job looks up sends by the message Telegram returned.
            table.index(["broadcast_id", "status"]);
        })
        .await
}
