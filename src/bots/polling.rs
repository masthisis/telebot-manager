//! Development long-polling: the same processing core the webhook uses, driven by
//! `getUpdates`. Production uses webhooks; this exists for local runs and sandboxes.

use crate::bots;
use crate::models::Bot;
use crate::telegram::TelegramGateway;

/// Polls once: fetches due updates with long-poll timeout, processes each through
/// the shared intake core, and returns the offset for the next call (the highest
/// `update_id` plus one). Processing errors are surfaced; callers decide whether
/// to keep polling.
pub async fn tick(bot: &Bot, offset: i64, timeout_seconds: u32) -> laravel::Result<i64> {
    let token = bot.decrypt_token()?;
    let updates = TelegramGateway::new()
        .get_updates(&token, offset, timeout_seconds)
        .await?;

    let mut offset = offset;
    for update in updates {
        offset = offset.max(update.update_id + 1);
        bots::intake::process(bot.clone(), update).await?;
    }

    Ok(offset)
}
