//! Sends one chunk of a broadcast, one message per subscriber, and closes the
//! broadcast once no recipients remain pending (spec 2.3).

use laravel::model::update;
use laravel::queue::{Queueable, job};

use crate::models::{Bot, Broadcast, BroadcastRecipient, BroadcastStatus, RecipientStatus, Subscriber};
use crate::telegram::TelegramGateway;

/// Subscribers processed by one job. 25 keeps a single attempt short enough to retry
/// cheaply when Telegram answers 429 or a network error occurs mid-chunk.
pub const CHUNK_SIZE: usize = 25;

#[derive(Queueable)]
pub struct SendBroadcastChunk {
    pub broadcast: Broadcast,
    pub subscribers: Vec<Subscriber>,
}

#[job(queue = "outbound", tries = 5, backoff = [10.seconds(), 30.seconds(), 60.seconds(), 120.seconds()])]
impl SendBroadcastChunk {
    async fn handle(self) -> laravel::Result<()> {
        let Some(bot) = Bot::find(self.broadcast.bot_id).await? else {
            return Ok(());
        };
        let token = bot.decrypt_token()?;
        let gateway = TelegramGateway::new();

        for subscriber in &self.subscribers {
            // A block can land between enqueue and send; skip rather than send.
            if subscriber.is_blocked {
                Self::finish_recipient(self.broadcast.id, subscriber.id, RecipientStatus::Skipped, None).await;
                continue;
            }

            match gateway
                .send_message(&token, subscriber.tg_user_id, self.broadcast.text.as_str())
                .await
            {
                Ok(message) => {
                    Self::finish_recipient(
                        self.broadcast.id,
                        subscriber.id,
                        RecipientStatus::Sent,
                        Some(message.message_id),
                    )
                    .await;
                }
                Err(error) => {
                    tracing::error!(
                        "broadcast {} failed for subscriber {}: {error}",
                        self.broadcast.id,
                        subscriber.id
                    );
                    Self::finish_recipient(self.broadcast.id, subscriber.id, RecipientStatus::Failed, None).await;
                }
            }
        }

        Self::close_if_finished(self.broadcast.id).await
    }
}

impl SendBroadcastChunk {
    /// Marks the (broadcast, subscriber) recipient row. A recipient deleted mid-flight
    /// is ignored: its send must not fail the rest of the chunk.
    async fn finish_recipient(broadcast_id: i64, subscriber_id: i64, status: RecipientStatus, message_id: Option<i64>) {
        let recipient = BroadcastRecipient::query()
            .filter(
                BroadcastRecipient::broadcast_id.eq(broadcast_id) & BroadcastRecipient::subscriber_id.eq(subscriber_id),
            )
            .first()
            .await;

        // A recipient deleted mid-flight is skipped: its send must not fail the chunk.
        let Some(mut recipient) = recipient.ok().flatten() else {
            return;
        };

        if let Err(error) = update!(recipient { status, message_id }).await {
            tracing::error!("broadcast {broadcast_id} recipient update failed: {error}");
        }
    }

    /// Flips the broadcast to its terminal status once every recipient is sent,
    /// failed, or skipped.
    async fn close_if_finished(broadcast_id: i64) -> laravel::Result<()> {
        let pending = BroadcastRecipient::query()
            .filter(
                BroadcastRecipient::broadcast_id.eq(broadcast_id)
                    & BroadcastRecipient::status.eq(RecipientStatus::Pending),
            )
            .count()
            .await?;

        if pending > 0 {
            return Ok(());
        }

        let sent = BroadcastRecipient::query()
            .filter(
                BroadcastRecipient::broadcast_id.eq(broadcast_id)
                    & BroadcastRecipient::status.eq(RecipientStatus::Sent),
            )
            .count()
            .await?;

        let mut broadcast = Broadcast::find_or_fail(broadcast_id).await?;
        update!(broadcast {
            status: if sent > 0 {
                BroadcastStatus::Sent
            } else {
                BroadcastStatus::Failed
            },
        })
        .await?;

        Ok(())
    }
}
