use std::sync::Arc;

use uuid::Uuid;

use super::*;
use crate::{
    domain::service::fakes::{FakeAccounts, FakeMailer, service},
    test_logs::Logs,
};

fn signup(email: &str) -> Signup {
    Signup {
        email: email.to_owned(),
        name: None,
        redirect_origins: Vec::new(),
    }
}

#[tokio::test]
async fn a_signup_makes_an_unproven_account_its_key_and_mails_a_link() {
    let accounts = FakeAccounts::with(vec![]);
    let mailer = Arc::new(FakeMailer::default());
    let service = service(&accounts, Some(&mailer));
    let signed = service
        .sign_up(
            signup(" me@acme.example "),
            "192.0.2.1",
            &IpLimiter::default(),
            100,
        )
        .await
        .unwrap();
    assert_eq!(
        signed.customer.name, "me@acme.example",
        "named after the email"
    );
    assert!(signed.customer.self_serve);
    assert!(signed.customer.email_unverified());
    assert_eq!(
        signed.key.id,
        accounts.keys.lock().unwrap()[&signed.customer.id][0].id
    );
    assert_eq!(mailer.links()[0].0, "me@acme.example");
}

#[tokio::test]
async fn an_invalid_signup_is_refused_before_any_limit() {
    let accounts = FakeAccounts::with(vec![]);
    let limiter = IpLimiter::default();
    for _ in 0..ACCOUNTS_PER_IP_PER_HOUR {
        limiter.record("192.0.2.1");
    }
    let service = service(&accounts, None);
    let refused = service
        .sign_up(signup("not an address"), "192.0.2.1", &limiter, 0)
        .await
        .unwrap_err();
    assert!(matches!(
        refused,
        SignupError::Failed(Error::InvalidRequest("invalid_billing_email"))
    ));
    let refused = service
        .sign_up(
            Signup {
                redirect_origins: vec!["not an origin".to_owned()],
                ..signup("me@acme.example")
            },
            "192.0.2.9",
            &limiter,
            100,
        )
        .await
        .unwrap_err();
    assert!(matches!(
        refused,
        SignupError::Failed(Error::InvalidRequest(_))
    ));
}

#[tokio::test]
async fn one_ip_makes_five_accounts_an_hour() {
    let accounts = FakeAccounts::with(vec![]);
    let service = service(&accounts, None);
    let limiter = IpLimiter::default();
    for n in 0..ACCOUNTS_PER_IP_PER_HOUR {
        service
            .sign_up(
                signup(&format!("{n}@acme.example")),
                "192.0.2.1",
                &limiter,
                100,
            )
            .await
            .unwrap();
    }
    assert!(matches!(
        service
            .sign_up(signup("six@acme.example"), "192.0.2.1", &limiter, 100)
            .await,
        Err(SignupError::Limited)
    ));
    service
        .sign_up(signup("six@acme.example"), "192.0.2.2", &limiter, 100)
        .await
        .unwrap();
}

#[tokio::test]
async fn one_email_makes_three_accounts_a_day_whatever_its_case() {
    let accounts = FakeAccounts::with(vec![]);
    let service = service(&accounts, None);
    let limiter = IpLimiter::default();
    for n in 0..ACCOUNTS_PER_EMAIL_PER_DAY {
        service
            .sign_up(
                signup("me@acme.example"),
                &format!("192.0.2.{n}"),
                &limiter,
                100,
            )
            .await
            .unwrap();
    }
    assert!(matches!(
        service
            .sign_up(signup("ME@acme.example"), "192.0.2.99", &limiter, 100)
            .await,
        Err(SignupError::Limited)
    ));
}

#[tokio::test]
async fn the_daily_cap_closes_signup_for_everyone() {
    let accounts = FakeAccounts::with(vec![]);
    let service = service(&accounts, None);
    let limiter = IpLimiter::default();
    for n in 0..2 {
        service
            .sign_up(
                signup(&format!("{n}@acme.example")),
                &format!("192.0.2.{n}"),
                &limiter,
                2,
            )
            .await
            .unwrap();
    }
    assert!(matches!(
        service
            .sign_up(signup("late@acme.example"), "192.0.2.50", &limiter, 2)
            .await,
        Err(SignupError::Limited)
    ));
}

#[tokio::test]
async fn a_link_that_cannot_be_mailed_does_not_fail_the_signup() {
    let accounts = FakeAccounts::with(vec![]);
    let service = service(&accounts, None);
    let signed = service
        .sign_up(
            signup("me@acme.example"),
            "192.0.2.1",
            &IpLimiter::default(),
            100,
        )
        .await
        .unwrap();
    assert!(signed.customer.email_unverified());
    let mailer = FakeMailer::failing();
    let service = super::super::fakes::service(&accounts, Some(&mailer));
    service
        .sign_up(
            signup("you@acme.example"),
            "192.0.2.1",
            &IpLimiter::default(),
            100,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn neither_the_address_nor_the_link_reaches_the_log() {
    let (logs, _guard) = Logs::capture();
    let accounts = FakeAccounts::with(vec![]);
    let mailer = FakeMailer::failing();
    let service = service(&accounts, Some(&mailer));
    let signed = service
        .sign_up(
            signup("secret-person@acme.example"),
            "192.0.2.1",
            &IpLimiter::default(),
            100,
        )
        .await
        .unwrap();
    service
        .send_verification(signed.customer.id, "secret-person@acme.example")
        .await
        .unwrap_err();

    let text = logs.text();
    assert!(
        text.contains("verification link was not delivered"),
        "{text}"
    );
    assert!(text.contains("mail_delivery"), "{text}");
    assert!(text.contains(&signed.customer.id.to_string()), "{text}");
    for leak in ["secret-person", "token=", "/verify", "192.0.2.1"] {
        assert!(!text.contains(leak), "{leak} in {text}");
    }
    assert!(!text.contains(&Uuid::nil().to_string()));
}
