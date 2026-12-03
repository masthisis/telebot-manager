//! Feature tests for the admin panel: auth gate, login, bots and broadcasts CRUD.

use app::models::{Bot, Broadcast, BroadcastRecipient, ModuleKey, User};
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;

async fn admin() -> laravel::Result<User> {
    let mut user = User::factory().create().await?;
    // The factory password is "password"; pin the email for the login form.
    update!(user {
        email: "admin@example.com".to_string()
    })
    .await?;
    Ok(user)
}

#[laravel::test]
async fn guests_are_redirected_to_login(app: Application) -> laravel::Result<()> {
    for path in ["/admin", "/admin/bots", "/admin/broadcasts"] {
        app.get(path).await.assert_redirect_to("/login");
    }

    Ok(())
}

#[laravel::test]
async fn admins_log_in_and_out(app: Application) -> laravel::Result<()> {
    let _admin = admin().await?;

    app.post("/login")
        .form([("email", "admin@example.com"), ("password", "wrong-password")])
        .await
        .assert_redirect();

    app.post("/login")
        .form([("email", "admin@example.com"), ("password", "password")])
        .await
        .assert_redirect_to("/admin");

    app.get("/admin").await.assert_ok().assert_see("داشبورد");

    app.post("/logout").await.assert_redirect_to("/login");
    app.get("/admin").await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn admins_create_edit_and_delete_bots(app: Application) -> laravel::Result<()> {
    let _admin = admin().await?;

    app.post("/login")
        .form([("email", "admin@example.com"), ("password", "password")])
        .await
        .assert_redirect_to("/admin");

    // Create from the form.
    app.post("/admin/bots")
        .form([("token", "123456:new-bot-token"), ("module_key", "subscription")])
        .await
        .assert_redirect_to("/admin/bots");

    let bot = Bot::query()
        .filter(Bot::slug.eq("123456"))
        .first()
        .await?
        .expect("bot created with derived slug");
    assert_eq!(bot.module_key, ModuleKey::Subscription);
    assert_eq!(bot.decrypt_token()?, "123456:new-bot-token");
    assert!(!bot.is_active);

    // Edit: name, price, channels, activation.
    app.post(format!("/admin/bots/{}", bot.id))
        .form([
            ("name", "ربات عضویت ویژه"),
            ("module_key", "subscription"),
            ("welcome_price", "500000"),
            ("source_channel_id", "-1001234"),
            ("support_group_id", ""),
            ("is_active", "1"),
        ])
        .await
        .assert_redirect_to("/admin/bots");

    let reloaded = Bot::find_or_fail(bot.id).await?;
    assert_eq!(reloaded.name, "ربات عضویت ویژه");
    assert!(reloaded.is_active);
    assert_eq!(reloaded.settings.welcome_price, 500000);
    assert_eq!(reloaded.settings.source_channel_id, Some(-1001234));
    // The token never travels through edit forms.
    assert_eq!(reloaded.decrypt_token()?, "123456:new-bot-token");

    app.get("/admin/bots").await.assert_ok().assert_see("123456");

    // Delete.
    app.post(format!("/admin/bots/{}/delete", bot.id))
        .await
        .assert_redirect_to("/admin/bots");
    let count = Bot::query().filter(Bot::id.eq(bot.id)).count().await?;
    assert_eq!(count, 0);

    Ok(())
}

#[laravel::test]
async fn admins_start_broadcasts_from_the_panel(app: Application) -> laravel::Result<()> {
    let _admin = admin().await?;

    let mut bot = Bot::factory().module(ModuleKey::Announcement).create().await?;
    update!(bot { is_active: true }).await?;

    for n in 0..3 {
        app::models::Subscriber::factory()
            .for_(app::models::Subscriber::bot, &bot)
            .state(move |subscriber, _| subscriber.tg_user_id(20_000 + n))
            .create()
            .await?;
    }

    let _queue = queue::fake();

    app.post("/login")
        .form([("email", "admin@example.com"), ("password", "password")])
        .await
        .assert_redirect_to("/admin");

    app.post("/admin/broadcasts")
        .form([("slug", bot.slug.as_str()), ("text", "سلام به همه")])
        .await
        .assert_redirect_to("/admin/broadcasts");

    let broadcast = Broadcast::query()
        .filter(Broadcast::bot_id.eq(bot.id))
        .first()
        .await?
        .expect("broadcast recorded");
    assert_eq!(broadcast.total_recipients, 3);

    let recipients = BroadcastRecipient::query()
        .filter(BroadcastRecipient::broadcast_id.eq(broadcast.id))
        .count()
        .await?;
    assert_eq!(recipients, 3);

    app.get("/admin/broadcasts").await.assert_ok().assert_see(&bot.slug);

    Ok(())
}
