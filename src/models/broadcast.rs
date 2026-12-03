//! Broadcasts: one announcement fanned out to every active subscriber of a bot
//! (spec 2.1–2.4). One row per send tracks delivery and the sent message id, which
//! the deletion job later uses to unsend broadcasts.

use laravel::model::{BelongsTo, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Bot, Subscriber};

/// Lifecycle of a broadcast. `Draft`/`Ready` arrive with the admin panel; the console
/// command goes straight to `Sending` after enqueuing chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastStatus {
    Draft,
    Ready,
    Sending,
    Sent,
    Failed,
    Cancelled,
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RecipientStatus {
    Pending,
    Sent,
    Failed,
    Skipped,
    Deleted,
}

#[model]
#[derive(Deserialize)]
pub struct Broadcast {
    pub id: i64,
    pub bot_id: i64,
    pub text: String,
    pub status: BroadcastStatus,
    #[default]
    pub total_recipients: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub bot: BelongsTo<Bot>,
}

impl Broadcast {
    /// Subscribers that still owe a send, in dispatch order. Loaded in two queries
    /// (pending recipients, then their subscribers) rather than a join, keeping the
    /// model layer on the typed query builder throughout.
    pub async fn pending_subscribers(&self) -> laravel::Result<Vec<Subscriber>> {
        let pending = crate::models::BroadcastRecipient::query()
            .filter(
                crate::models::BroadcastRecipient::broadcast_id.eq(self.id)
                    & crate::models::BroadcastRecipient::status.eq(RecipientStatus::Pending),
            )
            .get()
            .await?;

        let ids: Vec<i64> = pending.iter().map(|recipient| recipient.subscriber_id).collect();
        let mut subscribers = Subscriber::find_many(ids).await?;
        subscribers.retain(|subscriber| !subscriber.is_blocked);

        Ok(subscribers)
    }
}

#[factory(Broadcast)]
pub struct BroadcastFactory;

impl BroadcastFactory {
    fn definition(fake: &mut laravel::model::Faker) -> impl IntoCreate<Broadcast> {
        create!(Broadcast {
            bot: Bot::factory(),
            text: fake.sentence(),
            status: BroadcastStatus::Sending,
        })
    }
}

#[model]
pub struct BroadcastRecipient {
    pub id: i64,
    pub broadcast_id: i64,
    pub subscriber_id: i64,
    #[default]
    pub status: RecipientStatus,
    #[default]
    pub message_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub broadcast: BelongsTo<Broadcast>,
    #[belongs_to]
    pub subscriber: BelongsTo<Subscriber>,
}

#[factory(BroadcastRecipient)]
pub struct BroadcastRecipientFactory;

impl BroadcastRecipientFactory {
    fn definition(_fake: &mut laravel::model::Faker) -> impl IntoCreate<BroadcastRecipient> {
        create!(BroadcastRecipient {
            broadcast: Broadcast::factory(),
            subscriber: Subscriber::factory(),
        })
    }
}
