//! `bots:poll <slug>` — development long-poll loop over the shared intake core.

use std::time::Duration;

use laravel::console::{Console, command};

use crate::bots;
use crate::models::Bot;

/// Poll a bot's updates and process them in the foreground.
#[command("bots:poll")]
pub async fn poll(
    /// The slug of the bot to poll.
    slug: String,
    /// Long-poll timeout in seconds per getUpdates call.
    #[arg(long, default_value_t = 25)]
    timeout: u32,
    console: &mut Console,
) -> laravel::Result<()> {
    let Some(bot) = Bot::query().filter(Bot::slug.eq(slug.as_str())).first().await? else {
        console.error(format!("No bot with slug `{slug}`."));
        return Ok(());
    };

    console.info(format!("Polling `{slug}`… Ctrl-C stops. The offset resets on restart."));

    let mut offset: i64 = 0;
    loop {
        match bots::polling::tick(&bot, offset, timeout).await {
            Ok(next) => offset = next,
            Err(error) => {
                console.error(format!("Poll failed: {error}"));
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
    }
}
