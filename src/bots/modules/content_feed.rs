//! B6–B8 — Content-feed bots (spec 2.7): scheduled posts published from the Core
//! Platform feed tables into the feed chat. The publishing pipeline and Core Platform
//! port arrive with the queue issue.

use crate::bots::context::UpdateContext;

#[derive(Debug, Default)]
pub struct ContentFeedModule;

impl ContentFeedModule {
    pub async fn handle(&self, ctx: &UpdateContext) -> laravel::Result<()> {
        crate::bots::modules::announcement::welcome_shell(
            ctx,
            "این ربات محتوای دوره‌های آموزشی را در زمان‌بندی اعلام‌شده برای شما منتشر می‌کند.",
        )
        .await
    }
}
