//! Telegram webhook intake: the single entry point every update flows through.

use laravel::prelude::*;
use serde_json::json;
use tracing::error;

use crate::bots;
use crate::models::Bot;
use crate::telegram::types::Update;

/// `POST /api/telegram/webhook/{slug}`
///
/// Verifies the per-bot secret Telegram echoes in `X-Telegram-Bot-Api-Secret-Token`,
/// then hands the update to the shared processing core. Processing errors are logged
/// and answered with 200 — Telegram retries non-2xx answers forever, so a poison
/// update must not turn into an endless retry loop.
pub async fn receive(Params(slug): Params<String>, request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let Some(bot) = Bot::query()
        .filter(Bot::slug.eq(slug.as_str()) & Bot::is_active.eq(true))
        .first()
        .await?
    else {
        return Err(laravel::abort_with(404, "unknown bot"));
    };

    let Some(secret) = request.header("x-telegram-bot-api-secret-token") else {
        return Err(laravel::abort_with(401, "missing webhook secret"));
    };
    if !bots::registry::verify_webhook_secret(bot.settings.webhook_secret.as_deref(), secret) {
        return Err(laravel::abort_with(401, "invalid webhook secret"));
    }

    // Telegram's payload is foreign, so it is parsed with serde straight from the raw
    // body — the same pattern the framework recommends for signed webhooks.
    let payload = request.content().or_abort(400)?;
    let update: Update = serde_json::from_slice(payload.as_ref())
        .map_err(|err| laravel::abort_with(400, format!("invalid update payload: {err}")))?;

    if let Err(err) = bots::intake::process(bot, update).await {
        error!("webhook: failed to handle update: {err}");
    }

    Ok(Json(json!({ "ok": true })))
}
