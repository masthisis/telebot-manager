//! Broadcast lifecycle service: create, enqueue chunk jobs, and hand off to callers.

use laravel::model::create;

use crate::jobs::send_broadcast_chunk::{CHUNK_SIZE, SendBroadcastChunk};
use crate::models::{Bot, Broadcast, BroadcastRecipient, BroadcastStatus, Subscriber};

/// Starts a broadcast: records the broadcast and one pending recipient row per
/// addressable subscriber, then dispatches one chunk job per `CHUNK_SIZE`
/// subscribers onto the `outbound` queue. Returns the broadcast so callers (the
/// console command, later the admin panel) can report and track it.
pub async fn start(bot: &Bot, text: &str) -> laravel::Result<Broadcast> {
    let subscribers = Subscriber::query()
        .filter(Subscriber::bot_id.eq(bot.id) & Subscriber::is_blocked.eq(false))
        .order_by(Subscriber::id)
        .get()
        .await?;

    let broadcast = create!(Broadcast {
        bot_id: bot.id,
        text: text.to_string(),
        status: BroadcastStatus::Sending,
        total_recipients: subscribers.len() as i64,
    })
    .await?;

    for subscriber in &subscribers {
        create!(BroadcastRecipient {
            broadcast_id: broadcast.id,
            subscriber_id: subscriber.id,
        })
        .await?;
    }

    for chunk in subscribers.chunks(CHUNK_SIZE) {
        SendBroadcastChunk {
            broadcast: broadcast.clone(),
            subscribers: chunk.to_vec(),
        }
        .dispatch()
        .await?;
    }

    Ok(broadcast)
}
