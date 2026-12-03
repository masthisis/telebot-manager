use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;

use crate::http::handlers::{admin, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    // Admin panel session auth.
    route.get("/login", admin::auth::show_login);
    route.post("/login", admin::auth::login);
    route.post("/logout", admin::auth::logout);

    // Admin panel.
    route.get("/admin", admin::dashboard::show);
    route.get("/admin/bots", admin::bots::index);
    route.get("/admin/bots/new", admin::bots::create);
    route.post("/admin/bots", admin::bots::store);
    route.get("/admin/bots/{id}/edit", admin::bots::edit);
    route.post("/admin/bots/{id}", admin::bots::update);
    route.post("/admin/bots/{id}/delete", admin::bots::destroy);
    route.get("/admin/broadcasts", admin::broadcasts::index);
    route.get("/admin/broadcasts/new", admin::broadcasts::create);
    route.post("/admin/broadcasts", admin::broadcasts::store);

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
