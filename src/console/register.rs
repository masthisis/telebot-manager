//! `bots:register <token>` — validate a token with Telegram and store the bot.

use laravel::console::{Console, command};
use laravel::model::{create, update};
use laravel::str;

use crate::models::{Bot, BotSettings, ModuleKey};
use crate::telegram::TelegramGateway;

/// Register a bot from its BotFather token.
#[command("bots:register")]
pub async fn register(
    /// The bot token from @BotFather.
    token: String,
    /// Bot slug used in the webhook URL; defaults to the bot's username.
    #[arg(long)]
    slug: Option<String>,
    /// The module family this bot runs: referral, announcement, subscription,
    /// fanout, content_feed, or phone_support.
    #[arg(long, default_value = "referral")]
    module: String,
    /// Register the bot inactive.
    #[arg(long)]
    inactive: bool,
    /// Public base URL of this platform, e.g. https://example.com. When given, a
    /// webhook is registered at /api/telegram/webhook/{slug}.
    #[arg(long)]
    webhook_url: Option<String>,
    /// Remove any existing webhook instead of registering one.
    #[arg(long)]
    no_webhook: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let Some(module_key) = parse_module(&module) else {
        console.error(format!("Unknown module `{module}`."));
        return Ok(());
    };

    let me = match TelegramGateway::new().get_me(&token).await {
        Ok(me) => me,
        Err(error) => {
            console.error(format!("Telegram rejected the token: {error}"));
            return Ok(());
        }
    };

    let slug = slug.unwrap_or_else(|| me.username.clone().unwrap_or_else(|| me.id.to_string()));

    if let Some(existing) = Bot::query().filter(Bot::slug.eq(slug.as_str())).first().await? {
        if existing.tg_bot_id != Some(me.id) {
            console.error(format!(
                "Slug `{slug}` already belongs to bot {} — pick another with --slug.",
                existing.username.as_deref().unwrap_or(existing.name.as_str())
            ));
            return Ok(());
        }

        // Same bot re-registered: refresh the token and settings.
        let secret = str::random(40);
        let mut existing = existing;
        update!(existing {
            name: me.first_name.clone(),
            token: laravel::crypt::encrypt_string(&token)?,
            username: me.username.clone(),
            tg_bot_id: Some(me.id),
            module_key,
            is_active: !inactive,
            settings: BotSettings {
                webhook_secret: Some(secret.clone()),
                ..existing.settings
            },
        })
        .await?;

        register_webhook(&token, &slug, &secret, webhook_url.as_deref(), no_webhook, console).await?;
        console.success(format!("Updated bot `{slug}` (@{}).", me.first_name));
        return Ok(());
    }

    let secret = str::random(40);
    let settings = BotSettings {
        webhook_secret: Some(secret.clone()),
        ..BotSettings::default()
    };
    create!(Bot {
        name: me.first_name.clone(),
        slug: slug.clone(),
        module_key,
        token: laravel::crypt::encrypt_string(&token)?,
        username: me.username.clone(),
        tg_bot_id: Some(me.id),
        is_active: !inactive,
        settings,
    })
    .await?;

    register_webhook(&token, &slug, &secret, webhook_url.as_deref(), no_webhook, console).await?;
    console.success(format!(
        "Registered bot `{slug}` ({}{}) as {module_key:?}.",
        me.username.as_deref().unwrap_or("?"),
        if inactive { ", inactive" } else { "" },
    ));

    Ok(())
}

async fn register_webhook(
    token: &str,
    slug: &str,
    secret: &str,
    webhook_url: Option<&str>,
    no_webhook: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let gateway = TelegramGateway::new();

    if no_webhook {
        gateway.delete_webhook(token).await?;
        console.info("Deleted any existing webhook (polling mode).");
    } else if let Some(base) = webhook_url {
        let base = base.trim_end_matches('/');
        let url = format!("{base}/api/telegram/webhook/{slug}");
        gateway.set_webhook(token, &url, secret).await?;
        console.info(format!("Webhook registered at {url}."));
    } else {
        console.info("No --webhook-url given; webhook left as-is. Use bots:poll to run in polling mode.");
    }

    Ok(())
}

fn parse_module(value: &str) -> Option<ModuleKey> {
    match value {
        "referral" => Some(ModuleKey::Referral),
        "announcement" => Some(ModuleKey::Announcement),
        "subscription" => Some(ModuleKey::Subscription),
        "fanout" => Some(ModuleKey::Fanout),
        "content_feed" => Some(ModuleKey::ContentFeed),
        "phone_support" => Some(ModuleKey::PhoneSupport),
        _ => None,
    }
}
