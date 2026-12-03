//! The admin dashboard: platform counts at a glance.

use laravel::prelude::*;
use laravel::view;

use crate::models::{Bot, Broadcast, BroadcastStatus, ModuleKey, Subscriber, User};

/// The six module families, in canonical display order.
pub const MODULES: [ModuleKey; 6] = [
    ModuleKey::Referral,
    ModuleKey::Announcement,
    ModuleKey::Subscription,
    ModuleKey::Fanout,
    ModuleKey::ContentFeed,
    ModuleKey::PhoneSupport,
];

pub async fn show(user: Authenticated<User>) -> laravel::Result<Response> {
    let bots = Bot::query().get().await?;
    let subscribers = Subscriber::query().count().await?;
    let broadcasts = Broadcast::query().get().await?;

    let modules: Vec<(String, usize)> = MODULES
        .iter()
        .map(|key| {
            (
                format!("{key:?}").to_lowercase(),
                bots.iter().filter(|bot| bot.module_key == *key).count(),
            )
        })
        .collect();

    let sending = broadcasts
        .iter()
        .filter(|broadcast| broadcast.status == BroadcastStatus::Sending)
        .count();
    let sent = broadcasts
        .iter()
        .filter(|broadcast| broadcast.status == BroadcastStatus::Sent)
        .count();

    Ok(view(
        "admin.dashboard",
        data! {
            name => user.name,
            total_bots => bots.len(),
            total_subscribers => subscribers,
            total_broadcasts => broadcasts.len(),
            sending => sending,
            sent => sent,
            modules => modules,
        },
    )
    .into_response())
}
