//! Context handed to a bot module for one Telegram update.

use crate::models::{Bot, Subscriber};
use crate::telegram::types::Update;

/// Everything a module needs to handle a single update.
///
/// The token is decrypted once per webhook request, and the subscriber is synced before
/// dispatch, so modules can assume both exist. `my_chat_member` updates carry no message;
/// modules see them with `subscriber: None` when Telegram sends no user info.
pub struct UpdateContext {
    pub bot: Bot,
    /// Decrypted bot token, ready for gateway calls.
    pub token: String,
    /// The synced sender of this update, when it carries a user.
    pub subscriber: Option<Subscriber>,
    pub update: Update,
}

impl UpdateContext {
    /// The update's chat id, if it carries a message or callback.
    pub fn chat_id(&self) -> Option<i64> {
        self.update.message().map(|message| message.chat.id).or_else(|| {
            self.update
                .callback_query
                .as_ref()
                .and_then(|callback| callback.message.as_ref())
                .map(|message| message.chat.id)
        })
    }

    /// The command this update carries, if the message text starts with `/`.
    ///
    /// Returns `(command, payload)` in lowercase, trimmed, without the leading slash and
    /// without a `@botname` suffix. `/start ref_42` -> `("start", Some("ref_42"))`.
    pub fn command(&self) -> Option<(String, Option<String>)> {
        let text = self.update.message()?.text.as_deref()?.trim();
        if !text.starts_with('/') {
            return None;
        }

        let mut parts = text[1..].split_whitespace();
        let command = parts.next()?.to_lowercase();
        let command = command.split('@').next().unwrap_or_default().to_string();
        if command.is_empty() {
            return None;
        }

        let payload = parts.collect::<Vec<_>>().join(" ");
        Some((command, (!payload.is_empty()).then_some(payload)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(text: &str) -> UpdateContext {
        let bot: crate::models::Bot = serde_json::from_str(
            r#"{ "id": 1, "name": "Referral Bot", "slug": "referral", "module_key": "referral", "token": "encrypted", "username": "referral_bot", "is_active": true, "settings": {}, "created_at": "1970-01-01T00:00:00Z", "updated_at": "1970-01-01T00:00:00Z" }"#,
        )
        .expect("bot parses");

        UpdateContext {
            bot,
            token: "123456:abc".into(),
            subscriber: None,
            update: serde_json::from_str(
                &serde_json::json!({
                    "update_id": 1,
                    "message": {
                        "message_id": 1,
                        "chat": { "id": 42, "type": "private" },
                        "text": text,
                    }
                })
                .to_string(),
            )
            .expect("update parses"),
        }
    }

    #[test]
    fn parses_commands_with_and_without_payload() {
        assert_eq!(
            context("/start ref_42").command(),
            Some(("start".into(), Some("ref_42".into())))
        );
        assert_eq!(context("/start@SomeBot").command(), Some(("start".into(), None)));
        assert_eq!(context("/STATUS").command(), Some(("status".into(), None)));
        assert_eq!(context("hello").command(), None);
    }

    #[test]
    fn chat_id_prefers_message_then_callback() {
        assert_eq!(context("/start").chat_id(), Some(42));
    }
}
