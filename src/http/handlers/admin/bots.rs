//! Bot management: list, create, edit, activate, delete.

use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::view;
use serde_json::json;

use crate::models::{Bot, BotSettings, ModuleKey, Subscriber, User};

/// A bot row shaped for the template: never carries the token, encrypted or not.
fn bot_row(bot: &Bot) -> serde_json::Value {
    json!({
        "id": bot.id,
        "name": bot.name,
        "slug": bot.slug,
        "username": bot.username,
        "module_key": format!("{:?}", bot.module_key).to_lowercase(),
        "module_label": format!("{:?}", bot.module_key),
        "is_active": bot.is_active,
        "welcome_price": bot.settings.welcome_price,
        "source_channel_id": bot.settings.source_channel_id,
        "feed_chat_id": bot.settings.feed_chat_id,
        "support_group_id": bot.settings.support_group_id,
    })
}

pub async fn index(user: Authenticated<User>) -> laravel::Result<Response> {
    let bots = Bot::query().order_by(Bot::id).get().await?;

    let mut rows = Vec::with_capacity(bots.len());
    for bot in &bots {
        let subscribers = Subscriber::query()
            .filter(Subscriber::bot_id.eq(bot.id))
            .count()
            .await?;
        let mut row = bot_row(bot);
        row["subscribers"] = json!(subscribers);
        rows.push(row);
    }

    Ok(view("admin.bots.index", data! { name => user.name, bots => rows }).into_response())
}

pub async fn create(user: Authenticated<User>) -> laravel::Result<Response> {
    Ok(view("admin.bots.new", data! { name => user.name }).into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateBot {
    /// The bot token from @BotFather.
    #[validate(required, max_length(255))]
    token: String,
    /// Bot slug; defaults to the token before the first colon.
    #[validate(max_length(64))]
    slug: Option<String>,
    #[validate(required)]
    module_key: ModuleKey,
}

pub async fn store(_user: Authenticated<User>, Valid(form): Valid<CreateBot>) -> laravel::Result<Redirect> {
    let slug = form
        .slug
        .clone()
        .unwrap_or_else(|| form.token.split(':').next().unwrap_or("bot").to_string());

    create!(Bot {
        name: slug.clone(),
        slug,
        module_key: form.module_key,
        token: laravel::crypt::encrypt_string(&form.token)?,
        settings: BotSettings::default(),
    })
    .await?;

    Ok(Redirect::to("/admin/bots"))
}

pub async fn edit(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Response> {
    let bot = Bot::find_or_fail(id).await?;

    Ok(view("admin.bots.edit", data! { name => user.name, bot => bot_row(&bot) }).into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditBot {
    #[validate(required, max_length(120))]
    name: String,
    #[validate(required)]
    module_key: ModuleKey,
    #[validate(required)]
    #[serde(default)]
    welcome_price: i64,
    #[serde(default)]
    source_channel_id: Option<i64>,
    #[serde(default)]
    feed_chat_id: Option<i64>,
    #[serde(default)]
    support_group_id: Option<i64>,
    #[serde(default)]
    is_active: bool,
}

pub async fn update(
    _user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<EditBot>,
) -> laravel::Result<Redirect> {
    let mut bot = Bot::find_or_fail(id).await?;
    let existing_settings = bot.settings.clone();

    update!(bot {
        name: form.name,
        module_key: form.module_key,
        is_active: form.is_active,
        settings: BotSettings {
            welcome_price: form.welcome_price,
            source_channel_id: form.source_channel_id,
            feed_chat_id: form.feed_chat_id,
            support_group_id: form.support_group_id,
            ..existing_settings
        },
    })
    .await?;

    Ok(Redirect::to("/admin/bots"))
}

pub async fn destroy(_user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    let bot = Bot::find_or_fail(id).await?;
    bot.delete().await?;

    Ok(Redirect::to("/admin/bots"))
}
