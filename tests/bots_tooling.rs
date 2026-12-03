//! Feature tests for bot tooling: `bots:register` and the shared polling tick.

use app::bots;
use app::models::{Bot, ModuleKey, Subscriber};
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

fn get_me() -> serde_json::Value {
    json!({
        "ok": true,
        "result": {
            "id": 9110469573i64,
            "is_bot": true,
            "first_name": "Telebot Manager Test",
            "username": "telebot_manager_test_bot",
        }
    })
}

#[laravel::test]
async fn register_stores_the_bot_and_webhook(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with("*getMe", get_me())
        .with("*setWebhook", json!({ "ok": true, "result": true }));

    app.command("bots:register 123456:secret --module announcement --webhook-url https://panel.example.com")
        .await
        .assert_successful()
        .assert_error_output_contains("Registered bot");

    let bot = Bot::query()
        .filter(Bot::slug.eq("telebot_manager_test_bot"))
        .first()
        .await?
        .expect("bot stored");
    assert_eq!(bot.module_key, ModuleKey::Announcement);
    assert!(bot.is_active);
    assert_eq!(bot.tg_bot_id, Some(9110469573i64));
    assert_ne!(bot.token, "123456:secret", "token stored encrypted");
    assert_eq!(bot.decrypt_token()?, "123456:secret");

    let secret = bot
        .settings
        .webhook_secret
        .as_deref()
        .expect("webhook secret generated");

    http.assert_sent(|request| {
        request.url().contains("setWebhook")
            && request.data()["url"] == "https://panel.example.com/api/telegram/webhook/telebot_manager_test_bot"
            && request.data()["secret_token"] == secret
    });

    Ok(())
}

#[laravel::test]
async fn register_rejects_slugs_taken_by_other_bots(app: Application) -> laravel::Result<()> {
    // The factory bot has no tg_bot_id yet, so the slug reads as taken by another bot.
    let _http = client::fake().with(
        "*getMe",
        json!({
            "ok": true,
            "result": { "id": 42, "is_bot": true, "first_name": "Other", "username": "other_bot" }
        }),
    );

    let existing = Bot::factory().create().await?;

    app.command(&format!("bots:register 999:other --slug {}", existing.slug))
        .await
        .assert_successful()
        .assert_error_output_contains("already belongs");

    Ok(())
}

#[laravel::test]
async fn register_updates_an_existing_bot_in_place(app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("*getMe", get_me())
        .with("*setWebhook", json!({ "ok": true, "result": true }));

    app.command("bots:register 123456:secret --slug mybot")
        .await
        .assert_successful();

    // Re-registering the same Telegram bot refreshes the token without duplicating.
    app.command("bots:register 654321:newer --slug mybot --webhook-url https://x.example.com")
        .await
        .assert_successful()
        .assert_error_output_contains("Updated bot");

    let count = Bot::query().filter(Bot::slug.eq("mybot")).count().await?;
    assert_eq!(count, 1);

    let bot = Bot::query()
        .filter(Bot::slug.eq("mybot"))
        .first()
        .await?
        .expect("bot present");
    assert_eq!(bot.decrypt_token()?, "654321:newer");

    Ok(())
}

#[laravel::test]
async fn no_webhook_drops_the_webhook(app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with("*getMe", get_me())
        .with("*deleteWebhook", json!({ "ok": true, "result": true }));

    app.command("bots:register 123456:secret --slug pollbot --no-webhook")
        .await
        .assert_successful()
        .assert_error_output_contains("polling mode");

    http.assert_sent(|request| request.url().contains("deleteWebhook"));

    Ok(())
}

#[laravel::test]
async fn polling_tick_processes_updates_through_the_modules(_app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;
    let http = client::fake()
        .with(
            "*getUpdates*",
            json!({
                "ok": true,
                "result": [
                    {
                        "update_id": 10,
                        "message": {
                            "message_id": 1,
                            "from": { "id": 777, "is_bot": false, "first_name": "Poller" },
                            "chat": { "id": 777, "type": "private" },
                            "date": 1764800000,
                            "text": "/start",
                        }
                    },
                    { "update_id": 11 }
                ]
            }),
        )
        .with(
            "*sendMessage",
            json!({
                "ok": true,
                "result": {
                    "message_id": 5,
                    "chat": { "id": 777, "type": "private" },
                    "date": 1764800000,
                }
            }),
        );

    let next = bots::polling::tick(&bot, 10, 25).await?;

    assert_eq!(next, 12, "offset moves past the highest update_id");

    let subscriber = Subscriber::query()
        .filter(Subscriber::bot_id.eq(bot.id) & Subscriber::tg_user_id.eq(777))
        .first()
        .await?
        .expect("subscriber synced by the poller");

    assert_eq!(subscriber.first_name.as_deref(), Some("Poller"));
    http.assert_sent(|request| request.url().contains("sendMessage") && request.data()["chat_id"] == 777);

    Ok(())
}

#[laravel::test]
async fn polling_tick_without_updates_keeps_the_offset(_app: Application) -> laravel::Result<()> {
    let bot = Bot::factory().create().await?;
    let _http = client::fake().with("*getUpdates*", json!({ "ok": true, "result": [] }));

    let next = bots::polling::tick(&bot, 7, 25).await?;
    assert_eq!(next, 7);

    Ok(())
}
