//! B2 / B3 — Announcement bots (spec 2.4): drafts, scheduled sends, fanout broadcasts.
//!
//! The intake shell greets subscribers; the broadcast pipeline (queue jobs, recipient
//! batches, deletion, stuck recovery) arrives with the queue issue.

use crate::bots::context::UpdateContext;
use crate::telegram::TelegramGateway;

#[derive(Debug, Default)]
pub struct AnnouncementModule;

impl AnnouncementModule {
    pub async fn handle(&self, ctx: &UpdateContext) -> laravel::Result<()> {
        welcome_shell(
            ctx,
            "این ربات اطلاع‌رسانی رسمی است. پیام‌های اطلاع‌رسانی به‌صورت خودکار برای شما ارسال می‌شود.",
        )
        .await
    }
}

/// Shared `/start` + `/help` behaviour for the announcement-style modules. Non-command
/// texts are ignored by design: these bots broadcast, they do not converse.
pub async fn welcome_shell(ctx: &UpdateContext, about: &str) -> laravel::Result<()> {
    let Some((command, _)) = ctx.command() else {
        return Ok(());
    };
    if command != "start" && command != "help" {
        return Ok(());
    }

    let Some(chat_id) = ctx.chat_id() else {
        return Ok(());
    };

    TelegramGateway::new()
        .send_message(
            &ctx.token,
            chat_id,
            &format!("{about}\n\nبرای لغو دریافت پیام‌ها، ربات را مسدود (Block) کنید؛ سپس با /start می‌توانید دوباره فعال شوید."),
        )
        .await?;
    Ok(())
}
