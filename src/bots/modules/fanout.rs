//! B5 — Signal fanout bot (spec 2.6): copies/forwards source-channel messages to
//! subscribers. The per-subscriber copy jobs and rate-limited `outbound` queue arrive
//! with the queue issue.

use crate::bots::context::UpdateContext;

#[derive(Debug, Default)]
pub struct FanoutModule;

impl FanoutModule {
    pub async fn handle(&self, ctx: &UpdateContext) -> laravel::Result<()> {
        let source = ctx
            .bot
            .settings
            .source_channel_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "به‌زودی".into());

        crate::bots::modules::announcement::welcome_shell(
            ctx,
            &format!("این ربات سیگنال‌های کانال منبع را برای اعضا بازنشر می‌کند. کانال منبع: {source}"),
        )
        .await
    }
}
