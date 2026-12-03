//! Outgoing Telegram Bot API client built on the framework HTTP client.

use laravel::http::client::{self, PendingRequest};
use laravel::time::ToSpan;
use serde_json::json;

use crate::telegram::types::{ApiResponse, BotUser, Message, MessageId, Update, WebhookInfo};

pub const DEFAULT_API_BASE: &str = "https://api.telegram.org";

/// The update types the platform subscribes to, pre-serialized for both query strings
/// (getUpdates, where the value must be a flat string) and JSON bodies (setWebhook).
pub const ALLOWED_UPDATES_JSON: &str = r#"["message","edited_message","callback_query","my_chat_member"]"#;

/// Sends requests to the Bot API on behalf of one bot at a time.
///
/// Tokens arrive from the database (decrypted at the call site), so every method takes the
/// token explicitly instead of holding one in the struct.
#[derive(Clone, Debug)]
pub struct TelegramGateway {
    api_base: String,
}

impl TelegramGateway {
    pub fn new() -> Self {
        Self {
            api_base: DEFAULT_API_BASE.to_string(),
        }
    }

    /// Overrides the API base URL, used by tests and self-hosted proxies.
    pub fn with_api_base(mut self, api_base: impl Into<String>) -> Self {
        self.api_base = api_base.into();
        self
    }

    fn bot(&self, token: &str) -> PendingRequest {
        // The token is interpolated rather than URL-templated so the request path stays
        // byte-for-byte `bot<token>/...`, matching the Bot API contract (and our tests).
        client::base_url(format!("{}/bot{}/", self.api_base, token))
            .accept_json()
            .ensure_successful()
    }

    async fn decode<T: serde::de::DeserializeOwned>(response: client::Response) -> laravel::Result<T> {
        let payload: ApiResponse<T> = response.json()?;
        match (payload.ok, payload.result) {
            (true, Some(result)) => Ok(result),
            _ => Err(laravel::Error::msg(format!(
                "Telegram API error {}: {}",
                payload.error_code.unwrap_or_default(),
                payload.description.unwrap_or_else(|| "unknown".into())
            ))),
        }
    }

    pub async fn get_me(&self, token: &str) -> laravel::Result<BotUser> {
        Self::decode(self.bot(token).get("getMe").await?).await
    }

    pub async fn send_message(&self, token: &str, chat_id: i64, text: &str) -> laravel::Result<Message> {
        Self::decode(
            self.bot(token)
                .post("sendMessage")
                .json(json!({ "chat_id": chat_id, "text": text, "parse_mode": "HTML" }))
                .await?,
        )
        .await
    }

    pub async fn copy_message(
        &self,
        token: &str,
        chat_id: i64,
        from_chat_id: i64,
        message_id: i64,
    ) -> laravel::Result<MessageId> {
        Self::decode(
            self.bot(token)
                .post("copyMessage")
                .json(json!({
                    "chat_id": chat_id,
                    "from_chat_id": from_chat_id,
                    "message_id": message_id,
                }))
                .await?,
        )
        .await
    }

    pub async fn forward_message(
        &self,
        token: &str,
        chat_id: i64,
        from_chat_id: i64,
        message_id: i64,
    ) -> laravel::Result<Message> {
        Self::decode(
            self.bot(token)
                .post("forwardMessage")
                .json(json!({
                    "chat_id": chat_id,
                    "from_chat_id": from_chat_id,
                    "message_id": message_id,
                }))
                .await?,
        )
        .await
    }

    pub async fn answer_callback_query(
        &self,
        token: &str,
        callback_query_id: &str,
        text: &str,
    ) -> laravel::Result<bool> {
        Self::decode(
            self.bot(token)
                .post("answerCallbackQuery")
                .json(json!({
                    "callback_query_id": callback_query_id,
                    "text": text,
                }))
                .await?,
        )
        .await
    }

    /// Long-polls for updates. `offset` is the highest seen `update_id` plus one.
    pub async fn get_updates(&self, token: &str, offset: i64, timeout_seconds: u32) -> laravel::Result<Vec<Update>> {
        // Query parameters are flat key/value pairs, so `allowed_updates` is serialized as a
        // JSON string, exactly as the Bot API expects.
        let allowed_updates = ALLOWED_UPDATES_JSON;

        Self::decode(
            self.bot(token)
                .get("getUpdates")
                .query(json!({
                    "offset": offset,
                    "timeout": timeout_seconds,
                    "allowed_updates": allowed_updates,
                }))
                .timeout((i64::from(timeout_seconds) + 10).seconds())
                .await?,
        )
        .await
    }

    pub async fn set_webhook(&self, token: &str, url: &str, secret_token: &str) -> laravel::Result<bool> {
        Self::decode(
            self.bot(token)
                .post("setWebhook")
                .json(json!({
                    "url": url,
                    "secret_token": secret_token,
                    "allowed_updates": ["message", "edited_message", "callback_query", "my_chat_member"],
                }))
                .await?,
        )
        .await
    }

    pub async fn delete_webhook(&self, token: &str) -> laravel::Result<bool> {
        Self::decode(self.bot(token).post("deleteWebhook").json(json!({})).await?).await
    }

    pub async fn get_webhook_info(&self, token: &str) -> laravel::Result<WebhookInfo> {
        Self::decode(self.bot(token).get("getWebhookInfo").await?).await
    }

    /// Deletes a previously sent message. Telegram answers `result: true`, which this
    /// maps to `Ok(())`; anything else surfaces as an error.
    pub async fn delete_message(&self, token: &str, chat_id: i64, message_id: i64) -> laravel::Result<()> {
        let deleted: bool = Self::decode(
            self.bot(token)
                .post("deleteMessage")
                .json(json!({ "chat_id": chat_id, "message_id": message_id }))
                .await?,
        )
        .await?;

        if deleted {
            Ok(())
        } else {
            Err(laravel::Error::msg("Telegram refused to delete the message"))
        }
    }
}

impl Default for TelegramGateway {
    fn default() -> Self {
        Self::new()
    }
}
