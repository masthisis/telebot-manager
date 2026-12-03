//! Broadcast management: history and starting a new broadcast from the panel.

use laravel::prelude::*;
use laravel::view;
use serde_json::json;

use crate::bots;
use crate::models::{Bot, Broadcast, BroadcastRecipient, RecipientStatus, User};

pub async fn index(user: Authenticated<User>) -> laravel::Result<Response> {
    let broadcasts = Broadcast::query().order_by(Broadcast::id.desc()).get().await?;

    let mut rows = Vec::with_capacity(broadcasts.len());
    for broadcast in &broadcasts {
        let bot = Bot::find(broadcast.bot_id).await?;
        let count = |status: RecipientStatus| {
            BroadcastRecipient::query()
                .filter(BroadcastRecipient::broadcast_id.eq(broadcast.id) & BroadcastRecipient::status.eq(status))
                .count()
        };

        rows.push(json!({
            "id": broadcast.id,
            "bot": bot.map(|bot| bot.slug).unwrap_or_else(|| "deleted".into()),
            "text": broadcast.text,
            "status": format!("{:?}", broadcast.status).to_lowercase(),
            "total": broadcast.total_recipients,
            "sent": count(RecipientStatus::Sent).await?,
            "failed": count(RecipientStatus::Failed).await?,
            "created_at": broadcast.created_at.to_string(),
        }));
    }

    Ok(view(
        "admin.broadcasts.index",
        data! { name => user.name, broadcasts => rows },
    )
    .into_response())
}

pub async fn create(user: Authenticated<User>) -> laravel::Result<Response> {
    let bots = Bot::query().order_by(Bot::id).get().await?;

    let rows: Vec<serde_json::Value> = bots
        .iter()
        .map(|bot| json!({ "slug": bot.slug, "name": bot.name, "is_active": bot.is_active }))
        .collect();

    Ok(view("admin.broadcasts.new", data! { name => user.name, bots => rows }).into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateBroadcast {
    /// Slug of the bot to broadcast through.
    #[validate(required, max_length(64))]
    slug: String,
    #[validate(required, max_length(4096))]
    text: String,
}

pub async fn store(_user: Authenticated<User>, Valid(form): Valid<CreateBroadcast>) -> laravel::Result<Redirect> {
    let Some(bot) = Bot::query()
        .filter(Bot::slug.eq(form.slug.as_str()) & Bot::is_active.eq(true))
        .first()
        .await?
    else {
        return Err(laravel::abort_with(404, "unknown bot"));
    };

    bots::broadcast::start(&bot, &form.text).await?;

    Ok(Redirect::to("/admin/broadcasts"))
}
