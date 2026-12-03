//! B9 / B10 — Phone-support bots (spec 2.8): phone submission, SMS code verification,
//! then a support-agent contact for the purchased course. The SMS port and verification
//! flow arrive with the queue issue.

use crate::bots::context::UpdateContext;

#[derive(Debug, Default)]
pub struct PhoneSupportModule;

impl PhoneSupportModule {
    pub async fn handle(&self, ctx: &UpdateContext) -> laravel::Result<()> {
        crate::bots::modules::announcement::welcome_shell(
            ctx,
            "این ربات پشتیبانی تلفنی است. شماره تلفن خود را ارسال کنید تا کد تأیید برایتان پیامک شود؛ پس از تأیید، راه ارتباط با پشتیبان دوره شما نمایش داده می‌شود.",
        )
        .await
    }
}
