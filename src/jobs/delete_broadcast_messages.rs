//! Deletes every sent message of a broadcast (spec 2.4 "Delete from Telegram").
//!
//! Unlike the legacy script, sends are matched per (broadcast, subscriber) recipient
//! row — never by bot + message id alone — and each recipient's status is updated.

use laravel::model::update;
use laravel::queue::{Queueable, job};

use crate::models::{Bot, Broadcast, BroadcastRecipient, RecipientStatus};
use crate::telegram::TelegramGateway;

#[derive(Queueable)]
pub struct DeleteBroadcastMessages {
    pub broadcast: Broadcast,
}

#[job(queue = "outbound", tries = 3, backoff = [30.seconds(), 2.minutes()])]
impl DeleteBroadcastMessages {
    async fn handle(self) -> laravel::Result<()> {
        let Some(bot) = Bot::find(self.broadcast.bot_id).await? else {
            return Ok(());
        };
        let token = bot.decrypt_token()?;
        let gateway = TelegramGateway::new();

        let recipients = BroadcastRecipient::query()
            .filter(
                BroadcastRecipient::broadcast_id.eq(self.broadcast.id)
                    & BroadcastRecipient::status.eq(RecipientStatus::Sent),
            )
            .get()
            .await?;

        for mut recipient in recipients {
            let Some(message_id) = recipient.message_id else {
                continue;
            };

            let subscriber = crate::models::Subscriber::find(recipient.subscriber_id).await?;
            let Some(subscriber) = subscriber else {
                continue;
            };

            match gateway.delete_message(&token, subscriber.tg_user_id, message_id).await {
                Ok(()) => {
                    update!(recipient {
                        status: RecipientStatus::Deleted
                    })
                    .await?;
                }
                Err(error) => {
                    tracing::error!(
                        "delete broadcast {} message {message_id} failed: {error}",
                        self.broadcast.id
                    );
                }
            }
        }

        Ok(())
    }
}
