//! A self-serve customer proves its account email: Connect mails a
//! single-use link at signup, on request, and after the email changes, and
//! following it marks the email proven.
//!
//! Links are stored only as the SHA-256 of their token. Neither the token,
//! the link, the address nor the mailer's error text is ever logged.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, Utc};
use rand::RngCore as _;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;
use zeroize::Zeroizing;

use connect_core::domain::Error;

use super::{AccountsService, error_kind};
use crate::domain::models::{Customer, EMAIL_VERIFICATION_HOURS, Period};

/// Links one customer may be sent in an hour.
pub const LINKS_PER_HOUR: u64 = 3;

/// Why no new link was sent on request.
#[derive(Debug, thiserror::Error)]
pub enum ResendError {
    /// The email is proven already: 409 `email_verified`.
    #[error("email already verified")]
    EmailVerified,
    /// There is no account email to prove: 409 `billing_email_required`.
    #[error("no account email")]
    NoEmail,
    /// [`LINKS_PER_HOUR`] were sent this hour: 429 `verification_limit`.
    #[error("verification link limit reached")]
    Limited,
    /// The mail could not be sent: 502 `mail_failed`.
    #[error("verification mail failed")]
    MailFailed,
    /// Anything else, answered as the error.
    #[error(transparent)]
    Other(#[from] Error),
}

/// The SHA-256 a link's token is stored and looked up by.
pub(super) fn token_hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

impl AccountsService {
    /// Mails the customer a new verification link for `email`. Without a
    /// mailer this is `Conflict("mail_not_configured")`; a delivery that
    /// fails is logged and is `Conflict("mail_failed")`. The link is stored
    /// before it's sent, so a failed delivery still counts against the hourly
    /// limit.
    #[tracing::instrument(
        name = "accounts.verification.send",
        skip_all,
        fields(customer_id = %customer_id)
    )]
    pub async fn send_verification(&self, customer_id: Uuid, email: &str) -> Result<(), Error> {
        let mailer = self
            .mailer
            .as_ref()
            .ok_or(Error::Conflict("mail_not_configured"))?;
        let mut bytes = Zeroizing::new([0_u8; 32]);
        rand::rng().fill_bytes(&mut *bytes);
        let token = Zeroizing::new(URL_SAFE_NO_PAD.encode(*bytes));
        let expires_at = Utc::now() + Duration::hours(EMAIL_VERIFICATION_HOURS);
        self.accounts
            .create_email_verification(customer_id, email, &token_hash(&token), expires_at)
            .await?;
        let link = Zeroizing::new(format!(
            "{}/verify?token={}",
            self.public_base.as_str(),
            token.as_str()
        ));
        if mailer.deliver_verification(email, &link).await.is_err() {
            // The mailer's error can quote the address: only its kind here.
            tracing::warn!(
                error.kind = "mail_delivery",
                %customer_id,
                "verification link was not delivered"
            );
            return Err(Error::Conflict("mail_failed"));
        }
        Ok(())
    }

    /// After a account email change: mails the new address a link when the
    /// change left a self-serve customer unproven, within the hourly limit. A
    /// link that isn't sent is logged; the change stands, and the customer
    /// can ask again.
    pub(super) async fn email_changed(&self, customer: &Customer, previous: Option<&str>) {
        let Some(email) = customer.billing_email.as_deref() else {
            return;
        };
        if !customer.email_unverified()
            || previous.is_some_and(|previous| previous.eq_ignore_ascii_case(email))
        {
            return;
        }
        let since = Utc::now() - Duration::hours(1);
        let result = match self
            .accounts
            .email_verifications_since(customer.id, since)
            .await
        {
            Ok(sent) if sent >= LINKS_PER_HOUR => Err(Error::Conflict("verification_limit")),
            Ok(_) => self.send_verification(customer.id, email).await,
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            tracing::warn!(
                error.kind = error_kind(&error),
                customer_id = %customer.id,
                "verification link for a changed email was not sent"
            );
        }
    }

    /// The customer asks for a new link to its account email.
    pub async fn resend_verification(&self, customer_id: Uuid) -> Result<(), ResendError> {
        let customer = self
            .customer(customer_id, Period::containing(Utc::now()))
            .await?;
        if !customer.email_unverified() {
            return Err(ResendError::EmailVerified);
        }
        let Some(email) = customer.billing_email else {
            return Err(ResendError::NoEmail);
        };
        let since = Utc::now() - Duration::hours(1);
        if self
            .accounts
            .email_verifications_since(customer_id, since)
            .await?
            >= LINKS_PER_HOUR
        {
            return Err(ResendError::Limited);
        }
        match self.send_verification(customer_id, &email).await {
            Ok(()) => Ok(()),
            Err(Error::Conflict("mail_failed")) => Err(ResendError::MailFailed),
            Err(error) => Err(error.into()),
        }
    }

    /// Follows a mailed link: true when the token proved its customer's
    /// email. Whatever is wrong with the token (empty, unknown, used,
    /// expired, or for an email the account no longer has) is false.
    #[tracing::instrument(
        name = "accounts.verification.verify",
        skip_all,
        fields(customer_id = tracing::field::Empty, outcome = tracing::field::Empty)
    )]
    pub async fn verify_email(&self, token: &str) -> Result<bool, Error> {
        let span = tracing::Span::current();
        if token.is_empty() {
            span.record("outcome", "refused");
            return Ok(false);
        }
        let verified = self
            .accounts
            .verify_email(&token_hash(token))
            .await
            .inspect_err(|error| {
                span.record("outcome", error_kind(error));
            })?;
        if let Some(customer_id) = verified {
            span.record("customer_id", tracing::field::display(customer_id));
        }
        span.record(
            "outcome",
            if verified.is_some() {
                "verified"
            } else {
                "refused"
            },
        );
        Ok(verified.is_some())
    }
}

#[cfg(test)]
mod test;
