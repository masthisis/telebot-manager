//! Enum dispatch over the six bot module families.
//!
//! The owner's direction is one hand-written, configurable module per bot kind (spec 1.2),
//! so instead of a dynamic plugin registry the platform compiles exactly six modules and
//! dispatches on `ModuleKey`. New families are added to the enum plus one match arm —
//! a missing arm is a compile error, not a runtime surprise.

use crate::bots::context::UpdateContext;
use crate::bots::modules::{
    announcement::AnnouncementModule, content_feed::ContentFeedModule, fanout::FanoutModule,
    phone_support::PhoneSupportModule, referral::ReferralModule, subscription::SubscriptionModule,
};
use crate::models::ModuleKey;

/// The module registered for one bot kind. `for_key` never fails; adding a `ModuleKey`
/// variant without a module is a compile error through the exhaustive match below.
#[derive(Debug)]
pub enum Module {
    Referral(ReferralModule),
    Announcement(AnnouncementModule),
    Subscription(SubscriptionModule),
    Fanout(FanoutModule),
    ContentFeed(ContentFeedModule),
    PhoneSupport(PhoneSupportModule),
}

impl Module {
    pub fn for_key(key: ModuleKey) -> Self {
        match key {
            ModuleKey::Referral => Self::Referral(ReferralModule),
            ModuleKey::Announcement => Self::Announcement(AnnouncementModule),
            ModuleKey::Subscription => Self::Subscription(SubscriptionModule),
            ModuleKey::Fanout => Self::Fanout(FanoutModule),
            ModuleKey::ContentFeed => Self::ContentFeed(ContentFeedModule),
            ModuleKey::PhoneSupport => Self::PhoneSupport(PhoneSupportModule),
        }
    }

    pub fn key(&self) -> ModuleKey {
        match self {
            Self::Referral(_) => ModuleKey::Referral,
            Self::Announcement(_) => ModuleKey::Announcement,
            Self::Subscription(_) => ModuleKey::Subscription,
            Self::Fanout(_) => ModuleKey::Fanout,
            Self::ContentFeed(_) => ModuleKey::ContentFeed,
            Self::PhoneSupport(_) => ModuleKey::PhoneSupport,
        }
    }

    /// Handle one update. Errors propagate to the webhook, which logs them and still
    /// answers Telegram with 200 so a poison update is never retried forever.
    pub async fn handle(&self, ctx: &UpdateContext) -> laravel::Result<()> {
        match self {
            Self::Referral(module) => module.handle(ctx).await,
            Self::Announcement(module) => module.handle(ctx).await,
            Self::Subscription(module) => module.handle(ctx).await,
            Self::Fanout(module) => module.handle(ctx).await,
            Self::ContentFeed(module) => module.handle(ctx).await,
            Self::PhoneSupport(module) => module.handle(ctx).await,
        }
    }
}

/// The stateless per-bot webhook secret Telegram echoes back in the
/// `X-Telegram-Bot-Api-Secret-Token` header. Generated once at bot registration and stored
/// in `BotSettings`; passed to `setWebhook` when the webhook is registered.
///
/// Verification is constant time, so a mismatch reveals nothing about how many bytes
/// of the secret an attacker guessed.
pub fn verify_webhook_secret(expected: Option<&str>, header: &str) -> bool {
    let Some(expected) = expected else {
        return false;
    };

    if expected.len() != header.len() {
        return false;
    }

    // XOR-fold instead of `==` so the comparison time does not depend on the first
    // differing byte.
    expected
        .bytes()
        .zip(header.bytes())
        .fold(0u8, |diff, (a, b)| diff | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_only_the_whole_secret() {
        let secret = "5bdcc146bf60754e6a042426089575c75a003f08";
        assert!(verify_webhook_secret(
            Some(secret),
            "5bdcc146bf60754e6a042426089575c75a003f08"
        ));
        assert!(!verify_webhook_secret(
            Some(secret),
            "5bdcc146bf60754e6a042426089575c75a003f089d"
        ));
        assert!(!verify_webhook_secret(
            Some(secret),
            "5bdcc146bf60754e6a042426089575c75a003f09"
        ));
        assert!(!verify_webhook_secret(None, secret));
    }
}
