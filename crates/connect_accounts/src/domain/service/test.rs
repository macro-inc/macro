use chrono::Utc;
use uuid::Uuid;

use super::*;
use crate::domain::service::fakes::{FakeAccounts, FakeMailer, customer, service};

fn now_period() -> Period {
    Period::containing(Utc::now())
}

#[tokio::test]
async fn unknown_customers_are_not_found() {
    let accounts = FakeAccounts::with(vec![]);
    let service = service(&accounts, None);
    let unknown = Uuid::now_v7();
    assert!(matches!(
        service.customer(unknown, now_period()).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        service.usage(unknown, now_period()).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        service
            .update_customer(unknown, &CustomerChanges::default())
            .await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        service
            .update_account(unknown, &CustomerChanges::default())
            .await,
        Err(Error::NotFound)
    ));
}

#[tokio::test]
async fn the_operator_making_a_key_for_nobody_is_not_found_before_the_label_is_read() {
    let accounts = FakeAccounts::with(vec![]);
    let service = service(&accounts, None);
    let error = service
        .create_key_for(Uuid::now_v7(), Some("bad\0label"))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::NotFound));
}

#[tokio::test]
async fn a_key_label_is_validated() {
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![customer(id)]);
    let service = service(&accounts, None);
    let error = service
        .create_key(id, Some("bad\0label"))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::InvalidRequest("invalid_key_name")));
    let (key, _) = service.create_key(id, Some(" ci ")).await.unwrap();
    assert_eq!(key.name.as_deref(), Some("ci"));
}

fn self_serve(id: Uuid, email: &str) -> crate::domain::Customer {
    crate::domain::Customer {
        self_serve: true,
        email_verified_at: Some(Utc::now()),
        billing_email: Some(email.to_owned()),
        ..customer(id)
    }
}

fn new_email(email: &str) -> CustomerChanges {
    CustomerChanges {
        billing_email: Some(Some(email.to_owned())),
        ..CustomerChanges::default()
    }
}

#[tokio::test]
async fn a_self_serve_customer_changing_its_email_is_mailed_a_link() {
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![self_serve(id, "old@acme.example")]);
    let mailer = std::sync::Arc::new(FakeMailer::default());
    let service = service(&accounts, Some(&mailer));
    let updated = service
        .update_account(id, &new_email("new@acme.example"))
        .await
        .unwrap();
    assert!(updated.email_unverified());
    let links = mailer.links();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].0, "new@acme.example");
    assert!(
        links[0]
            .1
            .starts_with("https://connect.example/verify?token=")
    );
}

#[tokio::test]
async fn a_case_only_change_sends_no_link() {
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![self_serve(id, "me@acme.example")]);
    let mailer = std::sync::Arc::new(FakeMailer::default());
    let service = service(&accounts, Some(&mailer));
    service
        .update_account(id, &new_email("ME@acme.example"))
        .await
        .unwrap();
    assert!(mailer.links().is_empty());
}

#[tokio::test]
async fn an_operator_made_customer_changing_its_email_gets_no_link() {
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![customer(id)]);
    let mailer = std::sync::Arc::new(FakeMailer::default());
    let service = service(&accounts, Some(&mailer));
    service
        .update_account(id, &new_email("new@acme.example"))
        .await
        .unwrap();
    assert!(mailer.links().is_empty());
}

#[tokio::test]
async fn a_change_stands_when_its_link_cannot_be_sent() {
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![self_serve(id, "old@acme.example")]);
    let mailer = FakeMailer::failing();
    let service = service(&accounts, Some(&mailer));
    let updated = service
        .update_account(id, &new_email("new@acme.example"))
        .await
        .unwrap();
    assert_eq!(updated.billing_email.as_deref(), Some("new@acme.example"));
}

#[tokio::test]
async fn a_customer_keeps_its_last_key_and_the_operator_may_revoke_it() {
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![customer(id)]);
    let service = service(&accounts, None);
    let only = service.keys(id).await.unwrap()[0].id;
    assert!(matches!(
        service.revoke_key(id, only, true).await,
        Err(Error::Conflict("last_key"))
    ));
    let revoked = service.revoke_key(id, only, false).await.unwrap();
    assert!(revoked.revoked_at.is_some());
}

#[tokio::test]
async fn a_verification_link_is_stored_by_its_hash_for_the_address_it_proves() {
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![self_serve(id, "old@acme.example")]);
    let mailer = std::sync::Arc::new(FakeMailer::default());
    let service = service(&accounts, Some(&mailer));
    service
        .send_verification(id, "new@acme.example")
        .await
        .unwrap();
    let (_, link) = &mailer.links()[0];
    let token = link.rsplit_once("token=").unwrap().1;
    let verifications = accounts.verifications.lock().unwrap();
    assert_eq!(verifications[0].email, "new@acme.example");
    assert_eq!(verifications[0].token_hash, verification::token_hash(token));
}
