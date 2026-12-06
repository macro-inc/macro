//! Operator sign-in to `/admin`. Only Connect's operator account,
//! [`OPERATOR_EMAIL`], signs in, with an emailed one-time code and the current
//! code from the deployment's authenticator (TOTP, `CONNECT_ADMIN_TOTP_SECRET`),
//! which is independent of the mailbox. Both are checked on every attempt, and
//! a miss on either spends one of the emailed code's attempts. Nothing but a
//! hash is stored for a code or a session token, and nothing here logs an
//! address, a code or a token.

use std::{fmt, sync::Arc};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use email_address::{EmailAddress, Options};
use rand::{Rng as _, RngCore as _};
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq as _;
use zeroize::Zeroizing;

use super::{
    models::NewSession,
    ports::{AdminStore, Mailer},
    totp::Totp,
};
use connect_core::domain::Error;

/// The one address that may open `/admin`: the privacy policy limits
/// production access to Connect's operators. Plus-addresses and every other
/// @macro.com address are refused.
pub const OPERATOR_EMAIL: &str = "connect@macro.com";
/// Crockford base32: no I, L, O, or U.
pub const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// How many characters an emailed code has.
pub const CODE_LENGTH: usize = 8;
/// How long an emailed code lives.
pub const CODE_LIFETIME_SECS: f64 = 600.0;
/// Wrong guesses, of either factor, that use up an emailed code.
pub const MAX_CODE_ATTEMPTS: i32 = 5;
/// How long a session lives, and its cookie.
pub const SESSION_LIFETIME_SECS: u32 = 28_800;
/// The window every throttle counts hits in.
pub const THROTTLE_WINDOW_SECS: f64 = 900.0;
/// Login and verify requests one client IP may make in a window.
pub const IP_LIMIT: i64 = 20;
/// Codes one address may be sent in a window.
pub const EMAIL_LIMIT: i64 = 3;

/// Whether a request may go on, by its throttle bucket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Throttle {
    /// Under the limit.
    Allowed,
    /// Over the limit for this window.
    Limited,
}

/// A new session's token, as the cookie carries it. Only its hash is stored.
pub struct SessionToken(Zeroizing<String>);

impl SessionToken {
    fn new() -> Self {
        Self(Zeroizing::new(URL_SAFE_NO_PAD.encode(random_bytes::<32>())))
    }

    /// The token, for the cookie.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionToken(..)")
    }
}

/// What became of a code request. Recorded on its span; it names no address.
#[derive(Clone, Copy)]
enum CodeOutcome {
    NotAllowed,
    Withheld,
    ThrottleFailed,
    StoreFailed,
    Delivered,
    DeliveryFailed,
}

impl CodeOutcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::NotAllowed => "not_allowed",
            Self::Withheld => "withheld",
            Self::ThrottleFailed => "throttle_failed",
            Self::StoreFailed => "store_failed",
            Self::Delivered => "delivered",
            Self::DeliveryFailed => "delivery_failed",
        }
    }
}

/// Operator sign-in: codes, both factors, sessions and the throttles.
pub struct SignIn {
    store: Arc<dyn AdminStore>,
    mailer: Arc<dyn Mailer>,
    /// The second factor, independent of the mailbox.
    totp: Arc<Totp>,
}

impl SignIn {
    /// Sign-in over `store`, mailing codes through `mailer`, with `totp` as
    /// the second factor.
    pub fn new(store: Arc<dyn AdminStore>, mailer: Arc<dyn Mailer>, totp: Arc<Totp>) -> Self {
        Self {
            store,
            mailer,
            totp,
        }
    }

    /// Mails a new code if `input` is the operator's address and its throttle
    /// allows one. Answers nothing, so that a caller can't tell an allowed
    /// address from any other: everything that could differ is in the log,
    /// and only as an outcome.
    #[tracing::instrument(
        name = "admin.sign_in.request_code",
        skip_all,
        fields(allowed = tracing::field::Empty, outcome = tracing::field::Empty)
    )]
    pub async fn request_code(&self, input: &str) {
        let email = allowed_email(input);
        let span = tracing::Span::current();
        span.record("allowed", email.is_some());
        let outcome = match email {
            Some(email) => self.issue_code(&email).await,
            None => CodeOutcome::NotAllowed,
        };
        span.record("outcome", outcome.as_str());
    }

    async fn issue_code(&self, email: &str) -> CodeOutcome {
        let bucket = format!("email:{email}");
        match self.store.hit_throttle(&bucket, THROTTLE_WINDOW_SECS).await {
            Ok(hits) if hits > EMAIL_LIMIT => {
                tracing::info!("admin code withheld by the address throttle");
                return CodeOutcome::Withheld;
            }
            Ok(_) => {}
            Err(error) => {
                tracing::error!(%error, "admin code throttle failed");
                return CodeOutcome::ThrottleFailed;
            }
        }
        let code = Zeroizing::new(new_code());
        let salt = random_bytes::<16>();
        let hash = code_hash(&salt, &code);
        if let Err(error) = self
            .store
            .replace_code(email, &salt, &hash, CODE_LIFETIME_SECS)
            .await
        {
            tracing::error!(%error, "admin code could not be stored");
            return CodeOutcome::StoreFailed;
        }
        match self.mailer.deliver_code(email, &code).await {
            Ok(()) => {
                tracing::info!("admin code delivered");
                CodeOutcome::Delivered
            }
            // The mailer logs its own failure's kind; an error's text could
            // quote the address.
            Err(_) => {
                tracing::error!(error.kind = "mail_delivery", "admin code delivery failed");
                CodeOutcome::DeliveryFailed
            }
        }
    }

    /// Counts one hit on `bucket` against the per-IP limit. The caller names
    /// the bucket (the client's IP), before any address is read, so a refusal
    /// says nothing about one.
    pub async fn throttle(&self, bucket: &str) -> Result<Throttle, Error> {
        let hits = self
            .store
            .hit_throttle(bucket, THROTTLE_WINDOW_SECS)
            .await?;
        Ok(if hits > IP_LIMIT {
            Throttle::Limited
        } else {
            Throttle::Allowed
        })
    }

    /// Checks both factors against the live code for `input` and, when both
    /// hold, consumes the code and opens a session. `None` for a wrong code, a
    /// wrong authenticator code, a used-up or expired code, or an address
    /// that may not sign in, alike.
    #[tracing::instrument(
        name = "admin.sign_in.verify",
        skip_all,
        fields(outcome = tracing::field::Empty)
    )]
    pub async fn verify(
        &self,
        input: &str,
        code: &str,
        totp: &str,
    ) -> Result<Option<SessionToken>, Error> {
        let token = SessionToken::new();
        let accepted = match allowed_email(input) {
            Some(email) => {
                let code = Zeroizing::new(normalize_code(code));
                // Counted with the emailed code: a wrong one spends an attempt.
                let totp_ok = self.totp.verify_now(totp);
                let token_hash = sha256(token.as_str().as_bytes());
                self.store
                    .consume_code(
                        &email,
                        MAX_CODE_ATTEMPTS,
                        &|salt, stored| bool::from(code_hash(salt, &code).ct_eq(stored)) & totp_ok,
                        NewSession {
                            token_hash: &token_hash,
                            lifetime_secs: f64::from(SESSION_LIFETIME_SECS),
                        },
                    )
                    .await
            }
            None => Ok(false),
        };
        let outcome = match &accepted {
            Ok(true) => "signed_in",
            Ok(false) => "refused",
            Err(_) => "failed",
        };
        tracing::Span::current().record("outcome", outcome);
        Ok(accepted?.then_some(token))
    }

    /// The operator's address, if `token` is a live session of theirs. A
    /// session issued to any other address, before access was narrowed, is
    /// worth nothing.
    pub async fn operator_session(&self, token: &str) -> Result<Option<String>, Error> {
        let email = self.store.session_email(&sha256(token.as_bytes())).await?;
        Ok(email.filter(|email| is_operator(email)))
    }

    /// Ends the session `token` names, if there is one.
    pub async fn sign_out(&self, token: &str) -> Result<(), Error> {
        self.store.delete_session(&sha256(token.as_bytes())).await
    }
}

/// The address to send to, lowercased, if it may sign in. Spaces around the
/// input are trimmed in one pass and everything else goes to the parser.
pub(crate) fn allowed_email(input: &str) -> Option<String> {
    let input = input.trim_matches(' ');
    let parsed =
        EmailAddress::parse_with_options(input, Options::default().without_display_text()).ok()?;
    // Display text may be off, but the parser still takes `<a@macro.com>`.
    if parsed.email() != input || !is_operator(input) {
        return None;
    }
    Some(OPERATOR_EMAIL.to_owned())
}

fn is_operator(email: &str) -> bool {
    email.eq_ignore_ascii_case(OPERATOR_EMAIL)
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0_u8; N];
    rand::rng().fill_bytes(&mut bytes);
    bytes
}

fn new_code() -> String {
    let mut rng = rand::rng();
    (0..CODE_LENGTH)
        .map(|_| char::from(CODE_ALPHABET[rng.random_range(0..CODE_ALPHABET.len())]))
        .collect()
}

/// A typed code as stored: no spaces or dashes, upper case.
fn normalize_code(input: &str) -> String {
    input
        .chars()
        .filter(|character| !matches!(character, ' ' | '-'))
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

/// SHA-256 of `bytes`: how a session token is stored.
pub fn sha256(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

/// How an emailed code is stored: SHA-256 of its salt and the code.
pub fn code_hash(salt: &[u8], code: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(code.as_bytes());
    hasher.finalize().to_vec()
}

#[cfg(test)]
mod test;
