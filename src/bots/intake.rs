//! Shared update-processing core: one path for webhooks and the development poller.

use crate::bots::UpdateContext;
use crate::bots::registry::Module;
use crate::models::Bot;
use crate::models::Subscriber;
use crate::telegram::types::Update;

/// Processes one update for `bot`: syncs the sender as a subscriber (or applies a
/// membership transition), then hands the update to the bot's module.
///
/// Callers decide the error policy — the webhook route logs and answers 200 so a
/// poison update is never retried forever, while the poller can stop the loop.
pub async fn process(bot: Bot, update: Update) -> laravel::Result<()> {
    let token = bot.decrypt_token()?;

    if let Some(member) = update.my_chat_member.as_ref() {
        return Subscriber::apply_chat_member(bot.id, member).await;
    }

    let sender = update
        .message()
        .and_then(|message| message.from.as_ref())
        .or(update.callback_query.as_ref().map(|callback| &callback.from));

    let subscriber = match sender {
        Some(sender) => Some(Subscriber::sync_from(bot.id, sender).await?),
        None => None,
    };

    let ctx = UpdateContext {
        bot,
        token,
        subscriber,
        update,
    };

    Module::for_key(ctx.bot.module_key).handle(&ctx).await
}
