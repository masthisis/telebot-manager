use laravel::db::Json;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// The six bot module families the platform runs (docs/phased-plan.md section 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ModuleKey {
    Referral,
    Announcement,
    Subscription,
    Fanout,
    ContentFeed,
    PhoneSupport,
}

/// Per-bot configuration, stored as JSONB. Every field defaults so a fresh bot
/// runs on sane settings; module-specific fields are added as modules land.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Json)]
#[serde(rename_all = "snake_case", default)]
pub struct BotSettings {
    /// B1: membership price shown in the welcome message. [confirm]
    pub welcome_price: i64,
    /// B1: whether referrers get credited on successful referrals. [confirm]
    pub credit_referrers: bool,
    /// B5: source channel messages are broadcast from.
    pub source_channel_id: Option<i64>,
    /// B6-B8: channel content is published to.
    pub feed_chat_id: Option<i64>,
    /// B9/B10: group where support staff reply to tickets.
    pub support_group_id: Option<i64>,
    /// Random per-bot secret Telegram echoes in `X-Telegram-Bot-Api-Secret-Token`.
    /// Generated at bot registration, together with the `setWebhook` call. A bot without
    /// one has no registered webhook and its intake route answers 401.
    pub webhook_secret: Option<String>,
}

impl Default for BotSettings {
    fn default() -> Self {
        Self {
            welcome_price: 0,
            credit_referrers: true,
            source_channel_id: None,
            feed_chat_id: None,
            support_group_id: None,
            webhook_secret: None,
        }
    }
}

#[model]
#[derive(Deserialize)]
pub struct Bot {
    pub id: i64,
    pub name: String,
    #[column("slug")]
    pub slug: String,
    pub module_key: ModuleKey,
    /// AES-256 encrypted at rest; read through `laravel::crypt::decrypt_string`.
    pub token: String,
    #[default]
    pub username: Option<String>,
    #[default]
    pub tg_bot_id: Option<i64>,
    #[default]
    pub is_active: bool,
    #[default]
    pub settings: BotSettings,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Bot {
    pub fn decrypt_token(&self) -> laravel::Result<String> {
        laravel::crypt::decrypt_string(&self.token)
    }
}

#[factory(Bot)]
pub struct BotFactory;

impl BotFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Bot> {
        let username = fake.unique().user_name();
        create!(Bot {
            name: format!("{} Bot", username),
            slug: username.clone(),
            module_key: ModuleKey::Referral,
            token: laravel::crypt::encrypt_string("123456:secret-token").unwrap(),
            username: Some(username),
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|bot, _| bot.is_active(false))
    }

    pub fn module(self, module_key: ModuleKey) -> Self {
        self.state(move |bot, _| bot.module_key(module_key))
    }
}
