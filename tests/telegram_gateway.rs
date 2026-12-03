use app::telegram::TelegramGateway;
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn get_me_parses_the_bot_identity(app: Application) {
    let _app = app;
    let http = client::fake().with(
        "api.telegram.org/*",
        json!({
            "ok": true,
            "result": {
                "id": 9110469573i64,
                "is_bot": true,
                "first_name": "TelebotManagerTest",
                "username": "telebot_manager_test_bot",
            }
        }),
    );

    let gateway = TelegramGateway::new().with_api_base("https://api.telegram.org");
    let me = gateway.get_me("123456:abc").await.unwrap();

    assert_eq!(me.id, 9110469573);
    assert_eq!(me.username.as_deref(), Some("telebot_manager_test_bot"));
    http.assert_sent(|request| request.url() == "https://api.telegram.org/bot123456:abc/getMe");
}

#[laravel::test]
async fn send_message_posts_html_payload(app: Application) {
    let _app = app;
    let http = client::fake().with(
        "api.telegram.org/*",
        json!({
            "ok": true,
            "result": {
                "message_id": 42,
                "chat": { "id": 777, "type": "private" },
                "date": 1764800000,
                "text": "Welcome!",
            }
        }),
    );

    let gateway = TelegramGateway::new();
    let message = gateway.send_message("123456:abc", 777, "Welcome!").await.unwrap();

    assert_eq!(message.message_id, 42);
    assert_eq!(message.chat.id, 777);
    http.assert_sent(|request| {
        request.url() == "https://api.telegram.org/bot123456:abc/sendMessage"
            && request.data()["chat_id"] == 777
            && request.data()["text"] == "Welcome!"
            && request.data()["parse_mode"] == "HTML"
    });
}

#[laravel::test]
async fn api_errors_surface_as_failures(app: Application) {
    let _app = app;
    let http = client::fake().with(
        "api.telegram.org/*",
        client::response().status(400).json(json!({
            "ok": false,
            "error_code": 400,
            "description": "Bad Request: chat not found",
        })),
    );

    let gateway = TelegramGateway::new();
    let error = gateway.send_message("123456:abc", 1, "hi").await.unwrap_err();

    assert!(error.to_string().contains("chat not found"));
    http.assert_sent_count(1);
}

#[laravel::test]
async fn get_updates_carries_offset_and_timeout(app: Application) {
    let _app = app;
    let http = client::fake().with(
        "api.telegram.org/*",
        json!({
            "ok": true,
            "result": [
                { "update_id": 10, "message": {
                    "message_id": 1,
                    "chat": { "id": 5, "type": "private" },
                    "text": "/start ref_42",
                }},
                { "update_id": 11 },
            ],
        }),
    );

    let gateway = TelegramGateway::new();
    let updates = gateway.get_updates("123456:abc", 10, 25).await.unwrap();

    assert_eq!(updates.len(), 2);
    assert_eq!(updates[0].update_id, 10);
    let message = updates[0].message().unwrap();
    assert_eq!(message.text.as_deref(), Some("/start ref_42"));

    http.assert_sent(|request| {
        let query = request.url();
        query.contains("offset=10") && query.contains("timeout=25")
    });
}

#[laravel::test]
async fn copy_message_targets_from_chat(app: Application) {
    let _app = app;
    let http = client::fake().with(
        "api.telegram.org/*",
        json!({ "ok": true, "result": { "message_id": 99 } }),
    );

    let gateway = TelegramGateway::new();
    let copied = gateway.copy_message("123456:abc", 777, -100123, 42).await.unwrap();

    assert_eq!(copied.message_id, 99);
    http.assert_sent(|request| request.data()["from_chat_id"] == -100123 && request.data()["message_id"] == 42);
}
