//! Customer accounts, their keys, and the usage counted against them.

use chrono::{DateTime, Datelike as _, Months, NaiveDate, NaiveTime, Utc};
use uuid::Uuid;

use connect_core::domain::{CustomerApiKey, Error, models::validate_origin};

const MAX_KEY_NAME_CHARS: usize = 100;
/// An account name's longest form, in characters.
const MAX_NAME_CHARS: usize = 200;

/// The key a request came with, and whose it is.
#[derive(Clone, Copy, Debug)]
pub struct AuthenticatedKey {
    pub customer_id: Uuid,
    pub key_id: Uuid,
    pub suspended: bool,
    /// A self-serve customer that hasn't proven its billing email yet: the
    /// gateway routes refuse it.
    pub email_unverified: bool,
}

/// How long an emailed verification link works.
pub const EMAIL_VERIFICATION_HOURS: i64 = 24;

/// What a metered request counts as.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UsageKind {
    McpRequest,
    TokenExport,
    ConnectSession,
    ApiRequest,
}

impl UsageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::McpRequest => "mcp_request",
            Self::TokenExport => "token_export",
            Self::ConnectSession => "connect_session",
            Self::ApiRequest => "api_request",
        }
    }
}

/// A UTC calendar month, written `YYYY-MM`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Period {
    start: NaiveDate,
}

impl Period {
    pub fn containing(now: DateTime<Utc>) -> Self {
        Self {
            start: now.date_naive().with_day(1).unwrap_or_default(),
        }
    }

    /// The month named, or the one `now` is in.
    pub fn parse(text: Option<&str>, now: DateTime<Utc>) -> Result<Self, Error> {
        let Some(text) = text else {
            return Ok(Self::containing(now));
        };
        let invalid = Error::InvalidRequest("invalid_period");
        // `%Y` alone would take a signed or short year.
        let digits = |part: &str, length| {
            part.len() == length && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        match text.split_once('-') {
            Some((year, month)) if digits(year, 4) && digits(month, 2) => {
                NaiveDate::parse_from_str(&format!("{text}-01"), "%Y-%m-%d")
                    .map(|start| Self { start })
                    .map_err(|_| invalid)
            }
            _ => Err(invalid),
        }
    }

    pub fn start(self) -> NaiveDate {
        self.start
    }

    /// The first day of the next month.
    pub fn end(self) -> NaiveDate {
        self.start + Months::new(1)
    }

    pub fn starts_at(self) -> DateTime<Utc> {
        self.start.and_time(NaiveTime::MIN).and_utc()
    }

    pub fn ends_at(self) -> DateTime<Utc> {
        self.end().and_time(NaiveTime::MIN).and_utc()
    }

    pub fn label(self) -> String {
        self.start.format("%Y-%m").to_string()
    }
}

/// A customer, with its counts for the period it was read for.
#[derive(Clone, Debug)]
pub struct Customer {
    pub id: Uuid,
    pub name: String,
    pub suspended: bool,
    pub redirect_origins: Vec<String>,
    pub billing_email: Option<String>,
    pub created_at: DateTime<Utc>,
    pub active_keys: u32,
    pub active_users: u64,
    pub requests: u64,
    /// Signed itself up: brings its own OAuth client where Connect would use
    /// one of its own apps.
    pub self_serve: bool,
    /// When the billing email was proven. Operator-made customers are proven
    /// when made; a self-serve one when it follows the mailed link, and again
    /// after each change of its billing email.
    pub email_verified_at: Option<DateTime<Utc>>,
}

impl Customer {
    /// A self-serve customer that hasn't proven its billing email.
    pub fn email_unverified(&self) -> bool {
        self.self_serve && self.email_verified_at.is_none()
    }
}

#[derive(Clone, Debug)]
pub struct ApiKey {
    pub id: Uuid,
    pub name: Option<String>,
    pub prefix: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

pub struct NewCustomer {
    pub name: String,
    pub redirect_origins: Vec<String>,
    pub billing_email: Option<String>,
    pub self_serve: bool,
}

/// Changes to a customer. `None` leaves a field; `Some(None)` clears one.
#[derive(Default)]
pub struct CustomerChanges {
    pub name: Option<String>,
    pub redirect_origins: Option<Vec<String>>,
    pub billing_email: Option<Option<String>>,
    pub suspended: Option<bool>,
    pub self_serve: Option<bool>,
}

/// One key's count of one kind on one day.
pub struct UsageRow {
    pub key_id: Uuid,
    pub prefix: String,
    pub name: Option<String>,
    pub day: NaiveDate,
    pub kind: String,
    pub count: u64,
}

/// A label people typed: no control characters, which PostgreSQL refuses
/// (NUL) or which would break a page or a log line.
fn printable(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

pub fn valid_name(name: &str) -> Result<String, Error> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || !printable(name) {
        return Err(Error::InvalidRequest("invalid_name"));
    }
    Ok(name.to_owned())
}

pub fn valid_origins(origins: &[String]) -> Result<(), Error> {
    if origins.is_empty() {
        return Err(Error::InvalidRequest("redirect_origin_required"));
    }
    origins
        .iter()
        .try_for_each(|origin| validate_origin(origin))
}

pub fn valid_billing_email(email: &str) -> Result<String, Error> {
    let email = email.trim();
    if !email_address::EmailAddress::is_valid(email) {
        return Err(Error::InvalidRequest("invalid_billing_email"));
    }
    Ok(email.to_owned())
}

/// A key's label; blank is no label.
pub fn valid_key_name(name: Option<&str>) -> Result<Option<String>, Error> {
    let name = name.map(str::trim).filter(|name| !name.is_empty());
    if name.is_some_and(|name| name.chars().count() > MAX_KEY_NAME_CHARS || !printable(name)) {
        return Err(Error::InvalidRequest("invalid_key_name"));
    }
    Ok(name.map(str::to_owned))
}

#[async_trait::async_trait]
pub trait AccountRepository: Send + Sync {
    /// The key's owner, whether or not the customer is suspended.
    async fn authenticate_key(&self, key: &str) -> Result<AuthenticatedKey, Error>;
    /// Counts one successful request against the key today, and the user, if
    /// the request had one, as active this month.
    async fn record_usage(
        &self,
        customer_id: Uuid,
        key_id: Uuid,
        kind: UsageKind,
        user_id: Option<&str>,
    ) -> Result<(), Error>;
    async fn record_active_user(&self, customer_id: Uuid, user_id: &str) -> Result<(), Error>;
    /// One customer or all of them by creation time, counted over `period`.
    async fn customers(&self, id: Option<Uuid>, period: Period) -> Result<Vec<Customer>, Error>;
    /// How many customers have signed themselves up since `since`.
    async fn signups_since(&self, since: DateTime<Utc>) -> Result<u64, Error>;
    /// How many customers signed themselves up with `email` as their account
    /// email since `since`, ignoring letter case.
    async fn signups_by_email_since(&self, email: &str, since: DateTime<Utc>)
    -> Result<u64, Error>;
    async fn create_account(&self, customer: &NewCustomer)
    -> Result<(Uuid, CustomerApiKey), Error>;
    /// False when there is no such customer.
    async fn update_customer(&self, id: Uuid, changes: &CustomerChanges) -> Result<bool, Error>;
    /// Newest first, revoked ones included.
    async fn keys(&self, customer_id: Uuid) -> Result<Vec<ApiKey>, Error>;
    async fn create_key(
        &self,
        customer_id: Uuid,
        name: Option<&str>,
    ) -> Result<(ApiKey, CustomerApiKey), Error>;
    /// Revokes the customer's key. With `keep_last`, refuses to revoke the
    /// only active one.
    async fn revoke_key(
        &self,
        customer_id: Uuid,
        key_id: Uuid,
        keep_last: bool,
    ) -> Result<ApiKey, Error>;
    async fn usage(&self, customer_id: Uuid, period: Period) -> Result<Vec<UsageRow>, Error>;
    /// Keeps an emailed verification link for `email`, by its token's SHA-256.
    async fn create_email_verification(
        &self,
        customer_id: Uuid,
        email: &str,
        token_hash: &[u8; 32],
        expires_at: DateTime<Utc>,
    ) -> Result<(), Error>;
    /// How many verification links the customer was sent since `since`.
    async fn email_verifications_since(
        &self,
        customer_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<u64, Error>;
    /// Uses a verification link: once, before it expires, and only while it
    /// names the customer's current billing email (letter case aside). Then
    /// the customer's email is proven and its id returned; otherwise `None`.
    async fn verify_email(&self, token_hash: &[u8; 32]) -> Result<Option<Uuid>, Error>;
}

/// Delivers the link a self-serve customer proves its billing email with.
#[async_trait::async_trait]
pub trait Mailer: Send + Sync {
    /// Mails `link`, which proves `to` is the customer's when followed.
    async fn deliver_verification(
        &self,
        to: &str,
        link: &str,
    ) -> Result<(), connect_core::domain::MailError>;
}

#[cfg(test)]
mod test;
