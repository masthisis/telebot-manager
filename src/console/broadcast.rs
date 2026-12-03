//! `bots:broadcast <slug> <text...>` — fan a message out to a bot's subscribers.

use laravel::console::{Console, command};

use crate::bots;
use crate::models::{Bot, Broadcast};

/// Broadcast a message to every active subscriber of a bot.
#[command("bots:broadcast")]
pub async fn broadcast_message(
    /// The slug of the bot to broadcast through.
    slug: String,
    /// The message text to send, HTML formatted.
    text: Vec<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    let Some(bot) = Bot::query()
        .filter(Bot::slug.eq(slug.as_str()) & Bot::is_active.eq(true))
        .first()
        .await?
    else {
        console.error(format!("No active bot with slug `{slug}`."));
        return Ok(());
    };

    let text = text.join(" ");
    if text.trim().is_empty() {
        console.error("The message text is empty.");
        return Ok(());
    }

    let broadcast: Broadcast = bots::broadcast::start(&bot, &text).await?;
    console.success(format!(
        "Broadcast {id} queued for {total} subscribers on the outbound queue.",
        id = broadcast.id,
        total = broadcast.total_recipients,
    ));

    Ok(())
}
