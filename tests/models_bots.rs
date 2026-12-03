use app::models::{Bot, BotSettings, ModuleKey, Referral, Subscriber};
use laravel::testing::prelude::*;

#[laravel::test]
async fn bots_store_encrypted_tokens(app: Application) -> laravel::Result<()> {
    let _app = app;
    let bot = Bot::factory().module(ModuleKey::Subscription).create().await?;

    assert!(
        !bot.token.contains("secret-token") && bot.token != "123456:secret-token",
        "token must be stored encrypted, got: {}",
        bot.token
    );

    assert_eq!(bot.decrypt_token()?, "123456:secret-token");
    assert_eq!(bot.module_key, ModuleKey::Subscription);
    assert!(!bot.is_active);

    Ok(())
}

#[laravel::test]
async fn bot_settings_round_trip_through_jsonb(app: Application) -> laravel::Result<()> {
    let _app = app;
    let settings = BotSettings {
        welcome_price: 500,
        credit_referrers: false,
        source_channel_id: Some(-1001234),
        support_group_id: Some(-1009876),
        ..BotSettings::default()
    };

    let mut bot = Bot::factory().create().await?;
    laravel::model::update!(bot {
        settings: settings.clone()
    })
    .await?;

    let reloaded = Bot::find_or_fail(bot.id).await?;
    assert_eq!(reloaded.settings, settings);

    Ok(())
}

#[laravel::test]
async fn subscribers_are_unique_per_bot(app: Application) -> laravel::Result<()> {
    let _app = app;
    let bot = Bot::factory().create().await?;
    let other_bot = Bot::factory().create().await?;

    let subscriber = Subscriber::factory()
        .for_(Subscriber::bot, &bot)
        .state(|s, _| s.tg_user_id(1_000_000))
        .create()
        .await?;

    let duplicate = Subscriber::factory()
        .for_(Subscriber::bot, &bot)
        .state(|s, _| s.tg_user_id(1_000_000))
        .create()
        .await;
    assert!(duplicate.is_err(), "duplicate bot+tg_user_id must fail");

    let same_user_other_bot = Subscriber::factory()
        .for_(Subscriber::bot, &other_bot)
        .state(|s, _| s.tg_user_id(1_000_000))
        .create()
        .await?;
    assert_eq!(same_user_other_bot.tg_user_id, subscriber.tg_user_id);
    assert_ne!(same_user_other_bot.bot_id, subscriber.bot_id);

    Ok(())
}

#[laravel::test]
async fn referrals_link_two_subscribers(app: Application) -> laravel::Result<()> {
    let _app = app;
    let bot = Bot::factory().create().await?;
    let referrer = Subscriber::factory().for_(Subscriber::bot, &bot).create().await?;
    let invited = Subscriber::factory().for_(Subscriber::bot, &bot).create().await?;

    let referral = Referral::factory()
        .for_(Referral::bot, &bot)
        .for_(Referral::referrer, &referrer)
        .for_(Referral::invited, &invited)
        .create()
        .await?;

    assert_eq!(referral.bot_id, bot.id);
    assert_eq!(referral.referrer_id, referrer.id);
    assert_eq!(referral.invited_id, invited.id);
    assert_ne!(referral.referrer_id, referral.invited_id);
    assert!(referral.credited_at.is_none());

    let reloaded = Referral::find_or_fail(referral.id).await?;
    let loaded_referrer = reloaded.referrer().sole().await?;
    let loaded_invited = reloaded.invited().sole().await?;
    assert_eq!(loaded_referrer.bot_id, bot.id);
    assert_eq!(loaded_invited.bot_id, bot.id);

    Ok(())
}
