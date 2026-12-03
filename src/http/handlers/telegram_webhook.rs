//! Telegram webhook intake: the single entry point every update flows through.

use laravel::prelude::*;
use serde_json::json;
use tracing::error;

use crate::bots::UpdateContext;
use crate::bots::registry::{Module, verify_webhook_secret};
use crate::models::{Bot, Subscriber};
use crate::telegram::types::Update;

/// `POST /api/telegram/webhook/{slug}`
///
/// Verifies the per-bot secret Telegram echoes in `X-Telegram-Bot-Api-Secret-Token`,
/// syncs the subscriber, and dispatches to the module registered for the bot kind.
/// Module errors are logged and answered with 200 — Telegram retries non-2xx answers
/// forever, so a poison update must not turn into an endless retry loop.
pub async fn receive(Params(slug): Params<String>, request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let Some(bot) = Bot::query()
        .filter(Bot::slug.eq(slug.as_str()) & Bot::is_active.eq(true))
        .first()
        .await?
    else {
        return Err(laravel::abort_with(404, "unknown bot"));
    };

    let token = bot.decrypt_token()?;

    let Some(secret) = request.header("x-telegram-bot-api-secret-token") else {
        return Err(laravel::abort_with(401, "missing webhook secret"));
    };
    if !verify_webhook_secret(bot.settings.webhook_secret.as_deref(), secret) {
        return Err(laravel::abort_with(401, "invalid webhook secret"));
    }

    // Telegram's payload is foreign, so it is parsed with serde straight from the raw
    // body — the same pattern the framework recommends for signed webhooks.
    let payload = request.content().or_abort(400)?;
    let update: Update = serde_json::from_slice(payload.as_ref())
        .map_err(|error| laravel::abort_with(400, format!("invalid update payload: {error}")))?;

    // Member transitions arrive without a message: apply the block state directly.
    if let Some(member) = update.my_chat_member.as_ref() {
        if let Err(error) = Subscriber::apply_chat_member(bot.id, member).await {
            error!("webhook: subscriber sync failed for bot {slug}: {error}");
        }
        return Ok(Json(json!({ "ok": true })));
    }

    // Sync the sender from whichever part of the update carries a user.
    let sender = update
        .message()
        .and_then(|message| message.from.as_ref())
        .or(update.callback_query.as_ref().map(|callback| &callback.from));

    let subscriber = match sender {
        Some(sender) => match Subscriber::sync_from(bot.id, sender).await {
            Ok(subscriber) => Some(subscriber),
            Err(sync_error) => {
                error!("webhook: subscriber sync failed for bot {slug}: {sync_error}");
                None
            }
        },
        None => None,
    };

    let ctx = UpdateContext {
        bot,
        token,
        subscriber,
        update,
    };

    if let Err(handle_error) = Module::for_key(ctx.bot.module_key).handle(&ctx).await {
        error!("webhook: bot {slug} failed to handle update: {handle_error}");
    }

    Ok(Json(json!({ "ok": true })))
}
