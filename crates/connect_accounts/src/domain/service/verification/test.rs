use std::sync::Arc;

use uuid::Uuid;

use super::*;
use crate::domain::{
    models::Customer,
    service::fakes::{FakeAccounts, FakeMailer, customer, service},
};

fn unproven(id: Uuid) -> Customer {
    Customer {
        self_serve: true,
        email_verified_at: None,
        ..customer(id)
    }
}

#[tokio::test]
async fn a_new_link_is_refused_for_four_reasons() {
    let (proven, no_email, busy) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let accounts = FakeAccounts::with(vec![
        customer(proven),
        Customer {
            billing_email: None,
            ..unproven(no_email)
        },
        unproven(busy),
    ]);
    let mailer = Arc::new(FakeMailer::default());
    let service = service(&accounts, Some(&mailer));
    assert!(matches!(
        service.resend_verification(proven).await,
        Err(ResendError::EmailVerified)
    ));
    assert!(matches!(
        service.resend_verification(no_email).await,
        Err(ResendError::NoEmail)
    ));
    for _ in 0..LINKS_PER_HOUR {
        service.resend_verification(busy).await.unwrap();
    }
    assert!(matches!(
        service.resend_verification(busy).await,
        Err(ResendError::Limited)
    ));
    assert!(matches!(
        service.resend_verification(Uuid::now_v7()).await,
        Err(ResendError::Other(Error::NotFound))
    ));

    let failing = FakeMailer::failing();
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![unproven(id)]);
    assert!(matches!(
        super::super::fakes::service(&accounts, Some(&failing))
            .resend_verification(id)
            .await,
        Err(ResendError::MailFailed)
    ));
    assert!(matches!(
        super::super::fakes::service(&accounts, None)
            .resend_verification(id)
            .await,
        Err(ResendError::Other(Error::Conflict("mail_not_configured")))
    ));
}

#[tokio::test]
async fn a_mailed_link_proves_the_email_once() {
    let id = Uuid::now_v7();
    let accounts = FakeAccounts::with(vec![unproven(id)]);
    let mailer = Arc::new(FakeMailer::default());
    let service = service(&accounts, Some(&mailer));
    service.resend_verification(id).await.unwrap();
    let (_, link) = &mailer.links()[0];
    let token = link.rsplit_once("token=").unwrap().1;
    assert!(!service.verify_email("").await.unwrap());
    assert!(!service.verify_email("not-a-token").await.unwrap());
    assert!(service.verify_email(token).await.unwrap());
    assert!(!accounts.customer(id).unwrap().email_unverified());
    assert!(!service.verify_email(token).await.unwrap(), "used");
}

#[tokio::test]
async fn storage_failing_is_an_error_not_a_refusal() {
    let accounts = FakeAccounts::with(vec![]);
    *accounts.failing.lock().unwrap() = true;
    let service = service(&accounts, None);
    assert!(matches!(
        service.verify_email("token").await,
        Err(Error::Storage(_))
    ));
}
