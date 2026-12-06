//! What accounts are made of: customers, keys, usage and periods.

use chrono::{DateTime, Datelike as _, Months, NaiveDate, NaiveTime, Utc};
use nom::{
    IResult, Parser as _, bytes::complete::take_while_m_n, character::complete::char,
    combinator::all_consuming,
};
use uuid::Uuid;

use connect_core::domain::Error;

/// How long an emailed verification link works.
pub const EMAIL_VERIFICATION_HOURS: i64 = 24;

/// The key a request came with, and whose it is.
#[derive(Clone, Copy, Debug)]
pub struct AuthenticatedKey {
    /// The customer that owns the key.
    pub customer_id: Uuid,
    /// The key's id.
    pub key_id: Uuid,
    /// Whether the customer is suspended.
    pub suspended: bool,
    /// A self-serve customer that hasn't proven its account email yet: the
    /// gateway routes refuse it.
    pub email_unverified: bool,
}

/// What a metered request counts as.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UsageKind {
    /// A call through the MCP gateway.
    McpRequest,
    /// A user's token exported.
    TokenExport,
    /// A connect session started.
    ConnectSession,
    /// Any other customer-key request.
    ApiRequest,
}

impl UsageKind {
    /// The name usage is stored and reported under.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::McpRequest => "mcp_request",
            Self::TokenExport => "token_export",
            Self::ConnectSession => "connect_session",
            Self::ApiRequest => "api_request",
        }
    }
}

/// `YYYY-MM` as its year and month: exactly four digits, a dash, two
/// digits (`%Y` alone would take a signed or short year).
fn year_month(text: &str) -> Option<(i32, u32)> {
    let digits = |count| take_while_m_n(count, count, |c: char| c.is_ascii_digit());
    let parsed: IResult<&str, (&str, char, &str)> =
        all_consuming((digits(4), char('-'), digits(2))).parse(text);
    let (_, (year, _, month)) = parsed.ok()?;
    Some((year.parse().ok()?, month.parse().ok()?))
}

/// A UTC calendar month, written `YYYY-MM`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Period {
    start: NaiveDate,
}

impl Period {
    /// The month `now` is in.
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
        year_month(text)
            .and_then(|(year, month)| NaiveDate::from_ymd_opt(year, month, 1))
            .map(|start| Self { start })
            .ok_or(Error::InvalidRequest("invalid_period"))
    }

    /// The month's first day.
    pub fn start(self) -> NaiveDate {
        self.start
    }

    /// The first day of the next month.
    pub fn end(self) -> NaiveDate {
        self.start + Months::new(1)
    }

    /// The month's first instant.
    pub fn starts_at(self) -> DateTime<Utc> {
        self.start.and_time(NaiveTime::MIN).and_utc()
    }

    /// The next month's first instant.
    pub fn ends_at(self) -> DateTime<Utc> {
        self.end().and_time(NaiveTime::MIN).and_utc()
    }

    /// `YYYY-MM`.
    pub fn label(self) -> String {
        self.start.format("%Y-%m").to_string()
    }
}

/// A customer, with its counts for the period it was read for.
#[derive(Clone, Debug)]
pub struct Customer {
    /// Connect's id for it.
    pub id: Uuid,
    /// Its name.
    pub name: String,
    /// Whether its keys are refused.
    pub suspended: bool,
    /// The origins its users may be sent back to after connecting.
    pub redirect_origins: Vec<String>,
    /// Where its account notices go.
    pub billing_email: Option<String>,
    /// When it was made.
    pub created_at: DateTime<Utc>,
    /// Its keys that aren't revoked.
    pub active_keys: u32,
    /// Users active in the period.
    pub active_users: u64,
    /// Requests counted in the period.
    pub requests: u64,
    /// Signed itself up: brings its own OAuth client where Connect would use
    /// one of its own apps.
    pub self_serve: bool,
    /// When the account email was proven. Operator-made customers are proven
    /// when made; a self-serve one when it follows the mailed link, and again
    /// after each change of its account email.
    pub email_verified_at: Option<DateTime<Utc>>,
}

impl Customer {
    /// A self-serve customer that hasn't proven its account email.
    pub fn email_unverified(&self) -> bool {
        self.self_serve && self.email_verified_at.is_none()
    }
}

/// A customer's key, without its secret.
#[derive(Clone, Debug)]
pub struct ApiKey {
    /// The key's id.
    pub id: Uuid,
    /// The label its customer gave it.
    pub name: Option<String>,
    /// The secret's first characters, to tell keys apart.
    pub prefix: String,
    /// When it was made.
    pub created_at: DateTime<Utc>,
    /// When it last authenticated a request.
    pub last_used_at: Option<DateTime<Utc>>,
    /// When it was revoked.
    pub revoked_at: Option<DateTime<Utc>>,
}

/// A customer to make, its fields already validated.
pub struct NewCustomer {
    /// Its name.
    pub name: String,
    /// The origins its users may be sent back to.
    pub redirect_origins: Vec<String>,
    /// Where its account notices go.
    pub billing_email: Option<String>,
    /// Whether it signed itself up.
    pub self_serve: bool,
}

/// Changes to a customer. `None` leaves a field; `Some(None)` clears one.
#[derive(Default)]
pub struct CustomerChanges {
    /// A new name.
    pub name: Option<String>,
    /// New redirect origins.
    pub redirect_origins: Option<Vec<String>>,
    /// A new account email, or none.
    pub billing_email: Option<Option<String>>,
    /// Suspends or restores the customer.
    pub suspended: Option<bool>,
    /// Whether it counts as signed up by itself.
    pub self_serve: Option<bool>,
}

/// One key's count of one kind on one day.
pub struct UsageRow {
    /// The key.
    pub key_id: Uuid,
    /// The key's prefix.
    pub prefix: String,
    /// The key's label.
    pub name: Option<String>,
    /// The UTC day.
    pub day: NaiveDate,
    /// The [`UsageKind`]'s name.
    pub kind: String,
    /// How many.
    pub count: u64,
}
