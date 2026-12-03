//! End-to-end smoke tests against the live Telegram Bot API.
//!
//! Gated on `E2E_TELEGRAM_TOKEN`; when unset (local runs) each test skips with a
//! warning. CI sets the variable from the `TELEGRAM_BOT_TOKEN` secret. The token is
//! never printed, logged, or asserted on — only the identity Telegram returns for it.

use app::models::{Bot, Subscriber};
use laravel::testing::prelude::*;
use serde_json::json;

use app::telegram::TelegramGateway;

fn token() -> Option<String> {
    std::env::var("E2E_TELEGRAM_TOKEN")
        .ok()
        .filter(|token| !token.is_empty())
}

#[laravel::test]
async fn live_get_me_identifies_the_platform_bot(app: Application) -> laravel::Result<()> {
    let _app = app;
    let Some(token) = token() else {
        tracing::warn!("E2E_TELEGRAM_TOKEN not set; skipping live get_me smoke");
        return Ok(());
    };

    let me = TelegramGateway::new().get_me(&token).await?;

    assert!(me.is_bot, "the token must belong to a bot");
    assert!(
        me.username.as_deref().is_some_and(|name| !name.is_empty()),
        "the bot must expose a username"
    );
    tracing::info!(
        "live getMe ok: {} (@{})",
        me.first_name,
        me.username.unwrap_or_default()
    );

    Ok(())
}

#[laravel::test]
async fn live_webhook_info_is_readable(app: Application) -> laravel::Result<()> {
    let _app = app;
    let Some(token) = token() else {
        tracing::warn!("E2E_TELEGRAM_TOKEN not set; skipping live webhook info smoke");
        return Ok(());
    };

    let info = TelegramGateway::new().get_webhook_info(&token).await?;

    tracing::info!(
        "live getWebhookInfo ok: {} pending update(s)",
        info.pending_update_count
    );

    Ok(())
}

/// The full intake path, live: register the real bot (validating the token against
/// Telegram), drive a synthetic signed update through our own webhook route, and
/// prove the subscriber sync and module dispatch ran. The module's welcome send goes
/// out to Telegram for real; against a synthetic chat id Telegram answers with an
/// error, which intake logs and still answers 200 — exactly the poison-update
/// contract of the webhook route.
#[laravel::test]
async fn live_webhook_intake_from_registration_to_dispatch(app: Application) -> laravel::Result<()> {
    let Some(token) = token() else {
        tracing::warn!("E2E_TELEGRAM_TOKEN not set; skipping live intake smoke");
        return Ok(());
    };

    // Register the real bot; no --webhook-url, so its live webhook state is untouched.
    app.command(&format!("bots:register {token} --slug e2e-flow"))
        .await
        .assert_successful()
        .assert_error_output_contains("Registered bot");

    let bot = Bot::query()
        .filter(Bot::slug.eq("e2e-flow"))
        .first()
        .await?
        .expect("the real bot is registered");
    let secret = bot
        .settings
        .webhook_secret
        .as_deref()
        .expect("registration generates the webhook secret");

    let payload = json!({
        "update_id": 1,
        "message": {
            "message_id": 1,
            "from": { "id": 7355608i64, "is_bot": false, "first_name": "E2E Probe" },
            "chat": { "id": 7355608i64, "type": "private" },
            "date": 1764800000,
            "text": "/start",
        }
    });

    app.post("/api/telegram/webhook/e2e-flow")
        .header("x-telegram-bot-api-secret-token", secret)
        .header("content-type", "application/json")
        .body(payload.to_string())
        .await
        .assert_ok()
        .assert_json(json!({ "ok": true }));

    let subscriber = Subscriber::query()
        .filter(Subscriber::bot_id.eq(bot.id) & Subscriber::tg_user_id.eq(7355608i64))
        .first()
        .await?
        .expect("intake synced the subscriber");
    assert_eq!(subscriber.first_name.as_deref(), Some("E2E Probe"));

    Ok(())
}
