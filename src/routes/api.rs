use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::telegram_webhook;

pub fn routes(route: &mut Router) {
    route.post("/telegram/webhook/{slug}", telegram_webhook::receive);

    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route.fallback(async || laravel::abort(404));
}
