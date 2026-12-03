//! Feature tests for the broadcast pipeline: chunked dispatch, per-recipient
//! delivery tracking, broadcast closure, message deletion, and the console command.

use app::bots;
use app::jobs::delete_broadcast_messages::DeleteBroadcastMessages;
use app::jobs::send_broadcast_chunk::{CHUNK_SIZE, SendBroadcastChunk};
use app::models::{Bot, Broadcast, BroadcastRecipient, BroadcastStatus, ModuleKey, RecipientStatus, Subscriber};
use laravel::http::client;
use laravel::model::update;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::json;

/// A bot with `count` subscribers, none blocked.
async fn bot_with_subscribers(count: usize) -> laravel::Result<(Bot, Vec<Subscriber>)> {
    let mut bot = Bot::factory().module(ModuleKey::Announcement).create().await?;
    update!(bot { is_active: true }).await?;

    let mut subscribers = Vec::with_capacity(count);
    for n in 0..count {
        let subscriber = Subscriber::factory()
            .for_(Subscriber::bot, &bot)
            .state(move |subscriber, _| subscriber.tg_user_id(10_000 + n as i64))
            .create()
            .await?;
        subscribers.push(subscriber);
    }

    Ok((bot, subscribers))
}

fn delivered_message() -> serde_json::Value {
    json!({
        "ok": true,
        "result": {
            "message_id": 5077,
            "chat": { "id": 1, "type": "private" },
            "date": 1764800000,
        }
    })
}

#[laravel::test]
async fn broadcasting_dispatches_one_chunk_job_per_25_subscribers(_app: Application) -> laravel::Result<()> {
    let (bot, subscribers) = bot_with_subscribers(60).await?;
    let queue = queue::fake();

    let broadcast = bots::broadcast::start(&bot, "اطلاعیه مهم").await?;

    let expected_chunks = subscribers.len().div_ceil(CHUNK_SIZE);
    queue.assert_pushed_times::<SendBroadcastChunk>(expected_chunks);
    queue.assert_pushed_where::<SendBroadcastChunk>(|job| {
        job.broadcast.id == broadcast.id && job.subscribers.len() <= CHUNK_SIZE && job.queue() == "outbound"
    });

    let recipients = BroadcastRecipient::query()
        .filter(BroadcastRecipient::broadcast_id.eq(broadcast.id))
        .count()
        .await?;
    assert_eq!(recipients, 60);
    assert_eq!(broadcast.total_recipients, 60);

    Ok(())
}

#[laravel::test]
async fn blocked_subscribers_are_not_addressed(_app: Application) -> laravel::Result<()> {
    let (bot, subscribers) = bot_with_subscribers(3).await?;

    let mut first = Subscriber::find_or_fail(subscribers[0].id).await?;
    update!(first { is_blocked: true }).await?;

    let queue = queue::fake();
    let broadcast = bots::broadcast::start(&bot, "hello").await?;
    queue.assert_pushed_times::<SendBroadcastChunk>(1);

    let recipients = BroadcastRecipient::query()
        .filter(BroadcastRecipient::broadcast_id.eq(broadcast.id))
        .count()
        .await?;
    assert_eq!(recipients, 2);

    Ok(())
}

#[laravel::test]
async fn chunk_job_marks_recipients_and_closes_the_broadcast(_app: Application) -> laravel::Result<()> {
    let (bot, _subscribers) = bot_with_subscribers(3).await?;

    let http = client::fake().with("api.telegram.org/*", delivered_message());

    // No queue fake: the sync test connection runs each chunk inline.
    let broadcast = bots::broadcast::start(&bot, "hello").await?;

    let reloaded = Broadcast::find_or_fail(broadcast.id).await?;
    assert_eq!(reloaded.status, BroadcastStatus::Sent);

    let recipients = BroadcastRecipient::query()
        .filter(BroadcastRecipient::broadcast_id.eq(broadcast.id))
        .get()
        .await?;
    assert_eq!(recipients.len(), 3);
    assert!(
        recipients
            .iter()
            .all(|recipient| recipient.status == RecipientStatus::Sent && recipient.message_id == Some(5077))
    );

    http.assert_sent_count(3);
    http.assert_sent(|request| request.url().contains("sendMessage") && request.data()["text"] == "hello");

    Ok(())
}

#[laravel::test]
async fn failing_sends_fail_their_recipients_and_can_fail_the_broadcast(_app: Application) -> laravel::Result<()> {
    let (bot, _subscribers) = bot_with_subscribers(2).await?;

    let _http = client::fake().with(
        "api.telegram.org/*",
        client::response().status(403).json(json!({
            "ok": false,
            "error_code": 403,
            "description": "Forbidden: bot was blocked by the user",
        })),
    );

    let broadcast = bots::broadcast::start(&bot, "hello").await?;

    let reloaded = Broadcast::find_or_fail(broadcast.id).await?;
    assert_eq!(reloaded.status, BroadcastStatus::Failed);

    let failed = BroadcastRecipient::query()
        .filter(
            BroadcastRecipient::broadcast_id.eq(broadcast.id) & BroadcastRecipient::status.eq(RecipientStatus::Failed),
        )
        .count()
        .await?;
    assert_eq!(failed, 2);

    Ok(())
}

#[laravel::test]
async fn deletion_job_unsends_sent_messages(_app: Application) -> laravel::Result<()> {
    let (bot, _subscribers) = bot_with_subscribers(2).await?;

    // deleteMessage must answer `result: true`, not a message object, so its more
    // specific pattern is registered before the sendMessage wildcard.
    let http = client::fake()
        .with("*deleteMessage", json!({ "ok": true, "result": true }))
        .with("api.telegram.org/*", delivered_message());

    let broadcast = bots::broadcast::start(&bot, "to be deleted").await?;
    let reloaded = Broadcast::find_or_fail(broadcast.id).await?;
    assert_eq!(reloaded.status, BroadcastStatus::Sent);

    DeleteBroadcastMessages {
        broadcast: broadcast.clone(),
    }
    .dispatch()
    .await?;

    let deleted = BroadcastRecipient::query()
        .filter(
            BroadcastRecipient::broadcast_id.eq(broadcast.id) & BroadcastRecipient::status.eq(RecipientStatus::Deleted),
        )
        .count()
        .await?;
    assert_eq!(deleted, 2, "both sends deleted");

    http.assert_sent(|request| {
        request.url().contains("deleteMessage")
            && request.data()["message_id"] == 5077
            && request.data()["chat_id"] == 10_000
    });

    Ok(())
}

#[laravel::test]
async fn the_console_command_starts_a_broadcast(app: Application) -> laravel::Result<()> {
    let (bot, _subscribers) = bot_with_subscribers(2).await?;
    let queue = queue::fake();

    app.command(&format!("bots:broadcast {} Hello <b>world</b>", bot.slug))
        .await
        .assert_successful()
        .assert_error_output_contains("outbound queue");

    queue.assert_pushed_where::<SendBroadcastChunk>(|job| job.queue() == "outbound");

    let broadcast = Broadcast::query()
        .filter(Broadcast::bot_id.eq(bot.id))
        .first()
        .await?
        .expect("broadcast recorded");
    assert_eq!(broadcast.text, "Hello <b>world</b>");
    assert_eq!(broadcast.total_recipients, 2);

    // Unknown slug: graceful error, nothing queued.
    app.command("bots:broadcast missing-slug nope")
        .await
        .assert_successful()
        .assert_error_output_contains("No active bot");

    Ok(())
}

#[laravel::test]
async fn empty_text_is_rejected(app: Application) -> laravel::Result<()> {
    let (bot, _subscribers) = bot_with_subscribers(1).await?;

    app.command(&format!("bots:broadcast {}  ", bot.slug))
        .await
        .assert_successful()
        .assert_error_output_contains("empty");

    Ok(())
}
