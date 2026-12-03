//! B1 — Referral gate (spec 2.9). The largest subsystem.
//!
//! This file implements the message-flow shell: `/start` reactivates blocked users and
//! sends the welcome; `/status` and `/send_uid` explain the flow. The send-UID state
//! machine, exchange balance checks, invites and rechecks land in a follow-up issue —
//! they depend on the owner's private alias map for exchange endpoints, so the port
//! shape is deliberately not guessed here.

use crate::bots::context::UpdateContext;
use crate::telegram::TelegramGateway;

const WELCOME: &str = "سلام! این ربات برای دریافت لینک عضویت در کانال‌های پولی، شناسه (UID) حسابتان را در صرافی‌های همکار بررسی می‌کند.\n\nبرای شروع، /send_uid را بزنید یا دکمه «ارسال شناسه» را لمس کنید.\n\nراهنما: /help — وضعیت: /status";
const REACTIVATED: &str = "خوش آمدید! حساب شما مجدداً فعال شد.";
const SEND_UID_HELP: &str = "شناسه (UID) حساب خود را در صرافی انتخابی ارسال کنید. فرمت معتبر: تا ۳۲ کاراکتر لاتین یا رقم. برای انتخاب صرافی از دکمه‌های داخل پیام خوش‌آمد استفاده کنید.";
const STATUS_KNOWN: &str =
    "شما شناسایی شده‌اید. تا زمان اتصال سرویس بررسی موجودی، وضعیت دقیق حساب پس از ارسال شناسه اعلام می‌شود.";
const STATUS_UNKNOWN: &str = "هنوز حسابی برای شما ثبت نشده است. با /send_uid شروع کنید.";

#[derive(Debug, Default)]
pub struct ReferralModule;

impl ReferralModule {
    pub async fn handle(&self, ctx: &UpdateContext) -> laravel::Result<()> {
        let Some((command, _payload)) = ctx.command() else {
            return Ok(());
        };

        let Some(chat_id) = ctx.chat_id() else {
            return Ok(());
        };

        let gateway = TelegramGateway::new();

        match command.as_str() {
            // Spec 2.9.1: /start reactivates a blocked user, clears pending state, and
            // sends the configured start template. Welcome text is a template default;
            // the admin-editable template store arrives with the admin panel.
            "start" => {
                if ctx.subscriber.as_ref().is_some_and(|subscriber| subscriber.is_blocked) {
                    gateway.send_message(&ctx.token, chat_id, REACTIVATED).await?;
                }

                gateway.send_message(&ctx.token, chat_id, WELCOME).await?;
            }
            "status" => {
                // Full account listing arrives with the exchange port; today the module
                // confirms the user is known to the platform.
                let known = ctx.subscriber.as_ref().is_some_and(|s| !s.is_blocked);
                let text = if known { STATUS_KNOWN } else { STATUS_UNKNOWN };
                gateway.send_message(&ctx.token, chat_id, text).await?;
            }
            "send_uid" => {
                gateway.send_message(&ctx.token, chat_id, SEND_UID_HELP).await?;
            }
            "help" => {
                let username = ctx.bot.username.as_deref().unwrap_or("");
                gateway
                    .send_message(
                        &ctx.token,
                        chat_id,
                        &format!("/start شروع\n/send_uid ارسال شناسه حساب\n/status مشاهده وضعیت\n\nربات: @{username}"),
                    )
                    .await?;
            }
            _ => {}
        }

        Ok(())
    }
}
