use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bots", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table.string("module_key");
            table.text("token");
            table.string("username").nullable();
            table.big_integer("tg_bot_id").nullable();
            table.boolean("is_active").default(false);
            table.json("settings").default("{}");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("subscribers", |table| {
            table.id();
            table.foreign_id("bot_id").constrained().cascade_on_delete();
            table.big_integer("tg_user_id");
            table.string("username").nullable();
            table.string("first_name").nullable();
            table.string("last_name").nullable();
            table.boolean("is_blocked").default(false);
            table.timestamp("last_seen_at").nullable();
            table.timestamps();

            table.unique(["bot_id", "tg_user_id"]);
            table.index("last_seen_at");
        })
        .await?;

    tx.schema()
        .create("referrals", |table| {
            table.id();
            table.foreign_id("bot_id").constrained().cascade_on_delete();
            table
                .foreign_id("referrer_id")
                .references("subscribers")
                .cascade_on_delete();
            table
                .foreign_id("invited_id")
                .references("subscribers")
                .cascade_on_delete();
            table.timestamp("credited_at").nullable();
            table.timestamps();

            table.unique(["bot_id", "invited_id"]);
        })
        .await
}
