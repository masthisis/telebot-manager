//! Subscriber lifecycle sync, shared by every module.

use laravel::model::{create, update};

use crate::models::Subscriber;
use crate::telegram::types::{ChatMemberUpdated, FromUser};

impl Subscriber {
    /// Find or create the subscriber of `bot_id` behind `user`, refreshing their profile
    /// and `last_seen_at` on every update. New arrivals start unblocked.
    pub async fn sync_from(bot_id: i64, user: &FromUser) -> laravel::Result<Subscriber> {
        match Subscriber::query()
            .filter(Subscriber::bot_id.eq(bot_id) & Subscriber::tg_user_id.eq(user.id))
            .first()
            .await?
        {
            Some(mut subscriber) => {
                update!(subscriber {
                    username: user.username.clone(),
                    first_name: Some(user.first_name.clone()),
                    last_name: user.last_name.clone(),
                    last_seen_at: Some(laravel::now()),
                })
                .await?;

                Ok(subscriber)
            }
            None => {
                create!(Subscriber {
                    bot_id,
                    tg_user_id: user.id,
                    username: user.username.clone(),
                    first_name: Some(user.first_name.clone()),
                    last_name: user.last_name.clone(),
                    last_seen_at: Some(laravel::now()),
                })
                .await
            }
        }
    }

    /// Apply a `my_chat_member` transition: kicked or left marks the subscriber
    /// blocked, any member-like status reactivates them (spec 2.3 user lifecycle).
    pub async fn apply_chat_member(bot_id: i64, member: &ChatMemberUpdated) -> laravel::Result<()> {
        let Some(mut subscriber) = Subscriber::query()
            .filter(Subscriber::bot_id.eq(bot_id) & Subscriber::tg_user_id.eq(member.from.id))
            .first()
            .await?
        else {
            // Telegram may send member updates before any message; sync creates the row.
            let mut subscriber = Self::sync_from(bot_id, &member.from).await?;
            update!(subscriber {
                is_blocked: Self::is_blocked_status(member.new_chat_member_status())
            })
            .await?;
            return Ok(());
        };

        update!(subscriber {
            is_blocked: Self::is_blocked_status(member.new_chat_member_status()),
            last_seen_at: Some(laravel::now()),
        })
        .await?;

        Ok(())
    }

    fn is_blocked_status(status: &str) -> bool {
        matches!(status, "kicked" | "left")
    }
}
