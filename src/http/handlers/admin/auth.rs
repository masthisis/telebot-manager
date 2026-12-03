//! Login, logout, and the login page for the admin panel.

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::view;

use crate::models::User;

#[laravel::auth::page(login)]
pub async fn show_login() -> laravel::Result<Response> {
    Ok(view("admin.login", ()).into_response())
}

#[laravel::input]
#[validate(anyone)]
pub struct LoginForm {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

pub async fn login(auth: Auth<User>, Valid(form): Valid<LoginForm>) -> laravel::Result<Redirect> {
    auth.attempt(&form.email, &form.password)
        .remember(form.remember)
        .await?;

    Ok(Redirect::intended(crate::http::handlers::admin::dashboard::show, ()))
}

pub async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(Redirect::to("/login"))
}
