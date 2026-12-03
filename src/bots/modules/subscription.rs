//! B4 — Paid-subscription bot (spec 2.5): trial, membership price, renewal reminders,
//! expiry gating. The payment/reminders pipeline arrives with the queue issue.

use crate::bots::context::UpdateContext;

#[derive(Debug, Default)]
pub struct SubscriptionModule;

impl SubscriptionModule {
    pub async fn handle(&self, ctx: &UpdateContext) -> laravel::Result<()> {
        let price = ctx.bot.settings.welcome_price;
        let text = if price > 0 {
            format!(
                "این ربات عضویت پولی ارائه می‌دهد. مبلغ عضویت: {price} تومان.\nپس از پرداخت، لینک عضویت برای شما فعال می‌شود و یادآوری تمدید دریافت خواهید کرد."
            )
        } else {
            "این ربات عضویت پولی ارائه می‌دهد. برای اطلاع از مبلغ و نحوه پرداخت با پشتیبانی در تماس باشید.".to_string()
        };

        crate::bots::modules::announcement::welcome_shell(ctx, &text).await
    }
}
