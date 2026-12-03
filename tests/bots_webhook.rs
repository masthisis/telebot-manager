//! Feature tests for the webhook intake pipeline: secret verification, subscriber
//! sync, member transitions, and dispatch into every module family.

use app::bots::registry::verify_webhook_secret;
use app::models::{Bot, BotSettings, ModuleKey, Subscriber};
use laravel::http::client;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;

const SECRET: &str = "test-webhook-secret-0123456789abcdef";

async fn bot_with_secret(key: ModuleKey) -> laravel::Result<Bot> {
    let mut bot = Bot::factory().module(key).create().await?;
    update!(bot {
        is_active: true,
        settings: BotSettings {
            webhook_secret: Some(SECRET.into()),
            ..BotSettings::default()
        },
    })
    .await?;
    Ok(bot)
}

fn start_update(user_id: i64, text: &str) -> String {
    json!({
        "update_id": 1,
        "message": {
            "message_id": 1,
            "from": { "id": user_id, "is_bot": false, "first_name": "Test User" },
            "chat": { "id": user_id, "type": "private" },
            "date": 1764800000,
            "text": text,
        }
    })
    .to_string()
}

fn member_update(user_id: i64, status: &str) -> String {
    json!({
        "update_id": 2,
        "my_chat_member": {
            "chat": { "id": user_id, "type": "private" },
            "from": { "id": user_id, "is_bot": false, "first_name": "Test User" },
            "date": 1764800000,
            "old_chat_member": {
                "status": "member",
                "user": { "id": user_id, "is_bot": false, "first_name": "Test User" }
            },
            "new_chat_member": {
                "status": status,
                "user": { "id": user_id, "is_bot": false, "first_name": "Test User" }
            },
        }
    })
    .to_string()
}

#[laravel::test]
async fn webhook_welcomes_new_referral_subscribers(app: Application) -> laravel::Result<()> {
    let bot = bot_with_secret(ModuleKey::Referral).await?;
    let _token = bot.decrypt_token()?;

    let http = client::fake().with(
        "api.telegram.org/*",
        json!({
            "ok": true,
            "result": {
                "message_id": 7,
                "chat": { "id": 4242, "type": "private" },
                "date": 1764800000,
            }
        }),
    );

    app.post(format!("/api/telegram/webhook/{}", bot.slug))
        .header("x-telegram-bot-api-secret-token", SECRET)
        .header("content-type", "application/json")
        .body(start_update(4242, "/start"))
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true }));

    let subscriber = Subscriber::query()
        .filter(Subscriber::bot_id.eq(bot.id) & Subscriber::tg_user_id.eq(4242))
        .first()
        .await?
        .expect("subscriber synced");
    assert_eq!(subscriber.first_name.as_deref(), Some("Test User"));
    assert!(!subscriber.is_blocked);

    http.assert_sent(|request| {
        request.url().contains("sendMessage")
            && request.data()["chat_id"] == 4242
            && request.data()["text"].as_str().is_some_and(|text| text.contains("سلام"))
    });

    Ok(())
}

#[laravel::test]
async fn webhook_rejects_missing_and_invalid_secrets(app: Application) -> laravel::Result<()> {
    let bot = bot_with_secret(ModuleKey::Referral).await?;

    app.post(format!("/api/telegram/webhook/{}", bot.slug))
        .header("content-type", "application/json")
        .body(start_update(4242, "/start"))
        .await
        .assert_unauthorized();

    app.post(format!("/api/telegram/webhook/{}", bot.slug))
        .header("x-telegram-bot-api-secret-token", "wrong-secret")
        .header("content-type", "application/json")
        .body(start_update(4242, "/start"))
        .await
        .assert_unauthorized();

    // A bot with no registered webhook (no secret in settings) rejects everything.
    let mut unregistered = Bot::factory().create().await?;
    update!(unregistered { is_active: true }).await?;
    app.post(format!("/api/telegram/webhook/{}", unregistered.slug))
        .header("x-telegram-bot-api-secret-token", SECRET)
        .header("content-type", "application/json")
        .body(start_update(4242, "/start"))
        .await
        .assert_unauthorized();

    assert!(!verify_webhook_secret(None, SECRET));

    Ok(())
}

#[laravel::test]
async fn webhook_rejects_unknown_and_inactive_bots(app: Application) -> laravel::Result<()> {
    let inactive = Bot::factory().create().await?;

    app.post("/api/telegram/webhook/does-not-exist")
        .header("x-telegram-bot-api-secret-token", SECRET)
        .header("content-type", "application/json")
        .body(start_update(4242, "/start"))
        .await
        .assert_not_found();

    app.post(format!("/api/telegram/webhook/{}", inactive.slug))
        .header("x-telegram-bot-api-secret-token", SECRET)
        .header("content-type", "application/json")
        .body(start_update(4242, "/start"))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn member_transitions_block_and_unblock(app: Application) -> laravel::Result<()> {
    let bot = bot_with_secret(ModuleKey::Referral).await?;

    // Kicked marks the subscriber blocked; rejoining clears it again.
    for (status, blocked) in [("kicked", true), ("member", false)] {
        app.post(format!("/api/telegram/webhook/{}", bot.slug))
            .header("x-telegram-bot-api-secret-token", SECRET)
            .header("content-type", "application/json")
            .body(member_update(4242, status))
            .await
            .assert_ok();

        let subscriber = Subscriber::query()
            .filter(Subscriber::bot_id.eq(bot.id) & Subscriber::tg_user_id.eq(4242))
            .first()
            .await?
            .expect("subscriber exists");
        assert_eq!(subscriber.is_blocked, blocked, "status {status}");
    }

    Ok(())
}

#[laravel::test]
async fn every_module_family_greets_start(app: Application) -> laravel::Result<()> {
    let keys = [
        ModuleKey::Referral,
        ModuleKey::Announcement,
        ModuleKey::Subscription,
        ModuleKey::Fanout,
        ModuleKey::ContentFeed,
        ModuleKey::PhoneSupport,
    ];

    for key in keys {
        let bot = bot_with_secret(key).await?;
        let http = client::fake().with(
            "api.telegram.org/*",
            json!({
                "ok": true,
                "result": {
                    "message_id": 9,
                    "chat": { "id": 4242, "type": "private" },
                    "date": 1764800000,
                }
            }),
        );

        app.post(format!("/api/telegram/webhook/{}", bot.slug))
            .header("x-telegram-bot-api-secret-token", SECRET)
            .header("content-type", "application/json")
            .body(start_update(4242, "/start"))
            .await
            .assert_ok();

        http.assert_sent(|request| request.url().contains("sendMessage") && request.data()["chat_id"] == 4242);
    }

    Ok(())
}
