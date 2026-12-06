//! The signup page, and the page that shows a new account its key.

use askama::Template;
use connect_client::wire::SignedUp;

use crate::inbound::filters::{self, render};
use connect_site::render::page_with_copy;

/// What a person is told for an error code. Codes are for programs.
fn message(code: &str) -> &'static str {
    match code {
        "invalid_billing_email" => "That doesn't look like an email address.",
        "signup_limit" => "Too many signups right now. Give it a while and try again.",
        _ => "Something went wrong on our side. Try again.",
    }
}

#[derive(Template)]
#[template(path = "signup_form.html")]
struct SignupForm<'a> {
    message: Option<&'a str>,
    email: &'a str,
    base: &'a str,
}

/// The signup form: one field. `error` is an API error code, and `email` what
/// the person typed, so a refused form comes back filled in.
pub fn form(error: Option<&str>, email: &str, base: &str) -> String {
    let body = render(&SignupForm {
        message: error.map(message),
        email,
        base,
    });
    page_with_copy("Get a key | Macro Connect", &body, true)
}

#[derive(Template)]
#[template(path = "signup_created.html")]
struct Created<'a> {
    secret: &'a str,
    id: &'a str,
    name: &'a str,
    email: &'a str,
    base: &'a str,
}

/// Shown once, right after signup: the key, and what to do with it.
pub fn created(signed: &SignedUp, base: &str) -> String {
    let body = render(&Created {
        secret: &signed.secret,
        id: &signed.account.id,
        name: &signed.account.name,
        email: signed.account.billing_email.as_deref().unwrap_or_default(),
        base,
    });
    page_with_copy("Your key | Macro Connect", &body, true)
}

#[cfg(test)]
mod test;
