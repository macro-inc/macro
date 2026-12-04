//! What an agent teammate's team admins can see of it beside its DM: its
//! email, read only, and what it costs.
//!
//! The mail is the agent's own mailbox in email_service. An agent only ever
//! reaches its own; this is the one other way in, for the admins of its team,
//! and it never makes a mailbox for an agent that hasn't used one yet.

use std::future::Future;

use chrono::{DateTime, Datelike, Months, NaiveDate, NaiveTime, Utc};
use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt};
use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

pub use agent_mail_events::InjectionRisk;

use super::models::{TeamAgentError, TeamAgentRecord};
use super::ports::TeamAgentRepository;
use super::service::{acting_user, ensure_enabled, team_id};

#[cfg(test)]
mod test;

/// Longest message preview, in characters.
pub const PREVIEW_CHARS: usize = 160;

/// The agent's mailbox, made when the agent is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentMailbox {
    /// Its email address; `null` while it is being made.
    pub address: Option<String>,
    /// Set when a fake provider serves this deployment: no real mail moves.
    pub notice: Option<String>,
    /// Where making it stands.
    pub setup: TeamAgentMailboxSetup,
}

/// Where making the agent's mailbox stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(
    tag = "state",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum TeamAgentMailboxSetup {
    /// The mailbox exists.
    Ready,
    /// It is being made; no attempt has failed yet.
    Pending,
    /// The last attempt failed; it is tried again at `retry_at`.
    Failed {
        /// Why.
        reason: TeamAgentMailboxFailure,
        /// Attempts so far.
        attempts: u32,
        /// When it is tried again.
        retry_at: DateTime<Utc>,
    },
}

/// Why making an agent's mailbox failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TeamAgentMailboxFailure {
    /// The mail provider account has no mailbox left.
    MailboxLimit,
    /// The mail provider could not be reached or failed.
    ProviderUnavailable,
    /// The mail provider refused the request.
    Rejected,
    /// The mail provider refused Macro's key.
    KeyRefused,
    /// Agent teammates are off for the agent's creator.
    TeammatesOff,
    /// Macro failed.
    Internal,
}

/// Whether a message came in or went out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TeamAgentMailDirection {
    /// Received by the agent.
    Inbound,
    /// Sent by the agent.
    Outbound,
}

/// One message of the agent's mailbox. Its content is untrusted mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentMail {
    /// The provider's id.
    pub id: String,
    /// The conversation it belongs to.
    pub thread_id: Option<String>,
    /// In or out.
    pub direction: TeamAgentMailDirection,
    /// Sender address.
    pub from: String,
    /// Recipient addresses.
    pub to: Vec<String>,
    /// Copied addresses.
    pub cc: Vec<String>,
    /// Subject line.
    pub subject: String,
    /// Plain-text body, when the provider has one.
    pub text_body: Option<String>,
    /// HTML body, sanitized, when the provider has one. Untrusted HTML:
    /// render it only through the email renderer with remote images blocked.
    pub html_body: Option<String>,
    /// [`Self::html_body`] without the quoted thread, so the renderer can
    /// fold it. Untrusted HTML, like `html_body`.
    pub replyless_html_body: Option<String>,
    /// When the provider received or sent it.
    pub created_at: Option<DateTime<Utc>>,
}

/// A message in a list: [`TeamAgentMail`] with a short preview in place of
/// the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentMailSummary {
    /// The provider's id.
    pub id: String,
    /// The conversation it belongs to.
    pub thread_id: Option<String>,
    /// In or out.
    pub direction: TeamAgentMailDirection,
    /// Sender address.
    pub from: String,
    /// Recipient addresses.
    pub to: Vec<String>,
    /// Copied addresses.
    pub cc: Vec<String>,
    /// Subject line.
    pub subject: String,
    /// The body's start on one line, at most [`PREVIEW_CHARS`] characters.
    pub preview: Option<String>,
    /// When the provider received or sent it.
    pub created_at: Option<DateTime<Utc>>,
}

/// A page of the agent's messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentMailPage {
    /// Newest first.
    pub messages: Vec<TeamAgentMailSummary>,
    /// Pass as `cursor` for the next page; `null` on the last.
    pub next_cursor: Option<String>,
}

/// Which page of messages to read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailPageRequest {
    /// The previous page's `nextCursor`.
    pub cursor: Option<String>,
    /// 1 to 50; 20 when absent.
    pub limit: Option<u8>,
}

/// Where a message the agent sent stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamAgentMailSendState {
    /// Past a send cap; goes out at its `send_at`.
    Queued,
    /// Going out now; it can no longer be cancelled.
    Sending,
    /// The provider accepted it.
    Sent,
    /// The provider refused it for good.
    Failed,
}

/// One message as the agent's mailbox index holds it. Its content is
/// untrusted mail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentMailEntry {
    /// The provider's id; `queued-…` for a send that has not gone out.
    pub message_id: String,
    /// The conversation it belongs to.
    pub thread_id: Option<String>,
    /// In or out.
    pub direction: TeamAgentMailDirection,
    /// Sender address.
    pub from: String,
    /// Recipient addresses.
    pub to: Vec<String>,
    /// Copied addresses.
    pub cc: Vec<String>,
    /// Subject line.
    pub subject: String,
    /// The body's first line, short.
    pub preview: String,
    /// The plain-text body; absent from pages.
    pub text_body: Option<String>,
    /// When it was received or sent.
    pub at: DateTime<Utc>,
    /// The provider's prompt-injection verdict; advisory.
    pub injection_risk: InjectionRisk,
    /// On mail the agent sent; none on mail it received.
    pub send_state: Option<TeamAgentMailSendState>,
    /// For a queued send: when it is due to go out.
    pub send_at: Option<DateTime<Utc>>,
}

/// Where a page of the mailbox index starts: after this message, newest
/// first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentMailCursor {
    /// The last listed message's time.
    pub at: DateTime<Utc>,
    /// The last listed message.
    pub message_id: String,
}

/// A page of the agent's mailbox index, newest first, without bodies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamAgentMailIndexPage {
    /// Newest first.
    pub messages: Vec<TeamAgentMailEntry>,
    /// Where the next page starts; none on the last.
    pub next: Option<TeamAgentMailCursor>,
}

/// Messages as the mailbox host returns them, bodies included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailList {
    /// Newest first.
    pub messages: Vec<TeamAgentMail>,
    /// The cursor for the next page.
    pub next_cursor: Option<String>,
}

/// A calendar month, UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostMonth {
    first_day: NaiveDate,
    /// The first day of the next month.
    next_first_day: NaiveDate,
}

impl CostMonth {
    /// The month starting on `first_day`; refused when the next month is past
    /// the last date chrono represents.
    fn starting(first_day: NaiveDate) -> Result<Self, TeamAgentError> {
        let next_first_day = first_day
            .checked_add_months(Months::new(1))
            .ok_or(TeamAgentError::InvalidMonth)?;
        Ok(Self {
            first_day,
            next_first_day,
        })
    }

    /// Parse `YYYY-MM`.
    pub fn parse(value: &str) -> Result<Self, TeamAgentError> {
        if value.len() != 7 {
            return Err(TeamAgentError::InvalidMonth);
        }
        let first_day = NaiveDate::parse_from_str(&format!("{value}-01"), "%Y-%m-%d")
            .map_err(|_| TeamAgentError::InvalidMonth)?;
        Self::starting(first_day)
    }

    /// The month `now` falls in.
    pub fn containing(now: DateTime<Utc>) -> Result<Self, TeamAgentError> {
        let today = now.date_naive();
        Self::starting(today - chrono::Days::new(u64::from(today.day0())))
    }

    /// Its first day.
    pub fn first_day(self) -> NaiveDate {
        self.first_day
    }

    /// Every day of the month, in order.
    pub fn days(self) -> impl Iterator<Item = NaiveDate> {
        let end = self.next_first_day;
        self.first_day.iter_days().take_while(move |day| *day < end)
    }

    /// Whether `day` is in the month.
    fn contains(self, day: NaiveDate) -> bool {
        self.first_day <= day && day < self.next_first_day
    }

    /// Its start (inclusive) and end (exclusive) as UTC instants.
    pub fn bounds(self) -> (DateTime<Utc>, DateTime<Utc>) {
        (
            self.first_day.and_time(NaiveTime::MIN).and_utc(),
            self.next_first_day.and_time(NaiveTime::MIN).and_utc(),
        )
    }

    /// `YYYY-MM`.
    pub fn label(self) -> String {
        self.first_day.format("%Y-%m").to_string()
    }
}

/// Model cost on one UTC day, from the agent's AI usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyModelCost {
    /// The UTC day.
    pub day: NaiveDate,
    /// Cost cents of all the day's usage: provider cost, as AI billing
    /// prices it, whether or not billing counts it.
    pub cost_cents: i64,
    /// The part of `cost_cents` billing counts against the AI allowance.
    pub counted_cost_cents: i64,
}

/// The currency of every amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum CostCurrency {
    /// US dollars.
    Usd,
}

/// One UTC day of an agent's costs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentCostDay {
    /// The UTC day.
    pub date: NaiveDate,
    /// Model usage, in cents at provider cost: what the agent actually spent.
    pub model_cost_cents: i64,
}

/// What an agent cost in one month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct TeamAgentCosts {
    /// `YYYY-MM`, UTC.
    pub month: String,
    /// Always `usd`.
    pub currency: CostCurrency,
    /// Everything the agent spent, in cents: the sum of the costs below.
    pub total_cost_cents: i64,
    /// Model usage over the month, in cents at provider cost: the sum of the
    /// days'. Every model call the agent made, counted against an allowance
    /// or not.
    pub model_cost_cents: i64,
    /// The part of `model_cost_cents` counted against the AI allowance, as
    /// billing counts it (`count_usage`); agent session usage, for one, is
    /// not.
    pub counted_cost_cents: i64,
    /// Every day of the month, oldest first; a day without usage is zero.
    pub days: Vec<TeamAgentCostDay>,
}

impl TeamAgentCosts {
    /// The month's costs from its days with model usage.
    pub fn for_month(month: CostMonth, model: &[DailyModelCost]) -> Self {
        let days: Vec<TeamAgentCostDay> = month
            .days()
            .map(|date| TeamAgentCostDay {
                date,
                model_cost_cents: model
                    .iter()
                    .filter(|cost| cost.day == date)
                    .map(|cost| cost.cost_cents)
                    .sum(),
            })
            .collect();
        let model_cost_cents = days.iter().map(|day| day.model_cost_cents).sum();
        let counted_cost_cents = model
            .iter()
            .filter(|cost| month.contains(cost.day))
            .map(|cost| cost.counted_cost_cents)
            .sum();
        Self {
            month: month.label(),
            currency: CostCurrency::Usd,
            total_cost_cents: model_cost_cents,
            model_cost_cents,
            counted_cost_cents,
            days,
        }
    }
}

/// The body's start on one line, at most [`PREVIEW_CHARS`] characters.
fn preview(body: Option<&str>) -> Option<String> {
    let line = body?.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    if line.chars().count() <= PREVIEW_CHARS {
        return Some(line);
    }
    let mut cut: String = line.chars().take(PREVIEW_CHARS - 1).collect();
    cut.push('…');
    Some(cut)
}

impl From<TeamAgentMail> for TeamAgentMailSummary {
    fn from(mail: TeamAgentMail) -> Self {
        Self {
            preview: preview(mail.text_body.as_deref()),
            id: mail.id,
            thread_id: mail.thread_id,
            direction: mail.direction,
            from: mail.from,
            to: mail.to,
            cc: mail.cc,
            subject: mail.subject,
            created_at: mail.created_at,
        }
    }
}

/// An agent's mailbox, read only, through the service that hosts it.
pub trait AgentMailboxReader: Send + Sync + 'static {
    /// The agent's mailbox; never makes one.
    fn mailbox(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<TeamAgentMailbox, TeamAgentError>> + Send;

    /// A page of its messages, newest first; empty without a mailbox.
    fn messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: &MailPageRequest,
    ) -> impl Future<Output = Result<MailList, TeamAgentError>> + Send;

    /// One message, or `None` when it is not in the agent's mailbox.
    fn message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<TeamAgentMail>, TeamAgentError>> + Send;

    /// A page of its mailbox index, newest first, after `after`; empty
    /// without a mailbox.
    fn index(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&TeamAgentMailCursor>,
    ) -> impl Future<Output = Result<TeamAgentMailIndexPage, TeamAgentError>> + Send;

    /// One message of its mailbox index with its text body, or `None` when
    /// it is not in the agent's mailbox.
    fn index_entry(
        &self,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> impl Future<Output = Result<Option<TeamAgentMailEntry>, TeamAgentError>> + Send;
}

/// An agent's model cost per day, priced as AI billing prices usage.
pub trait AgentModelCosts: Send + Sync + 'static {
    /// The days in `[start, end)` with usage, oldest first.
    fn daily_model_cost(
        &self,
        agent: &MacroUserIdStr<'_>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<DailyModelCost>, TeamAgentError>> + Send;
}

/// What team admins see of an agent beside its DM.
pub trait TeamAgentOversight: Send + Sync + 'static {
    /// The agent's mailbox address, if it has one.
    fn mailbox(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<TeamAgentMailbox, TeamAgentError>> + Send;

    /// A page of the agent's messages, newest first.
    fn mail(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        page: MailPageRequest,
    ) -> impl Future<Output = Result<TeamAgentMailPage, TeamAgentError>> + Send;

    /// One of the agent's messages.
    fn mail_message(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> impl Future<Output = Result<TeamAgentMail, TeamAgentError>> + Send;

    /// A page of the agent's mailbox index, newest first, after `after`.
    fn mail_index(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        after: Option<TeamAgentMailCursor>,
    ) -> impl Future<Output = Result<TeamAgentMailIndexPage, TeamAgentError>> + Send;

    /// One message of the agent's mailbox index, with its text body.
    fn mail_entry(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> impl Future<Output = Result<TeamAgentMailEntry, TeamAgentError>> + Send;

    /// What the agent cost in `month`, the current UTC month when absent.
    fn costs(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        month: Option<CostMonth>,
    ) -> impl Future<Output = Result<TeamAgentCosts, TeamAgentError>> + Send;
}

/// [`TeamAgentOversight`] over its ports.
pub struct AgentOversight<Repository, Flags, Mailboxes, Costs> {
    repository: Repository,
    flags: Option<Flags>,
    mailboxes: Mailboxes,
    costs: Costs,
}

impl<Repository, Flags, Mailboxes, Costs> AgentOversight<Repository, Flags, Mailboxes, Costs> {
    /// Without `flags`, every read is refused, like the rest of agent
    /// teammates.
    pub fn new(
        repository: Repository,
        flags: Option<Flags>,
        mailboxes: Mailboxes,
        costs: Costs,
    ) -> Self {
        Self {
            repository,
            flags,
            mailboxes,
            costs,
        }
    }
}

impl<Repository, Flags, Mailboxes, Costs> AgentOversight<Repository, Flags, Mailboxes, Costs>
where
    Repository: TeamAgentRepository,
    Flags: FeatureFlags + 'static,
{
    /// The agent, when the receipt's admin is in the rollout and the agent is
    /// on the receipt's team; `NotFound` for anyone else's agent or an
    /// account that isn't one.
    async fn team_agent(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentRecord, TeamAgentError> {
        ensure_enabled(self.flags.as_ref(), &acting_user(receipt)?).await?;
        let team_id = team_id(receipt)?;
        self.repository
            .get(agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team_id)
            .ok_or(TeamAgentError::NotFound)
    }
}

impl<Repository, Flags, Mailboxes, Costs> TeamAgentOversight
    for AgentOversight<Repository, Flags, Mailboxes, Costs>
where
    Repository: TeamAgentRepository,
    Flags: FeatureFlags + 'static,
    Mailboxes: AgentMailboxReader,
    Costs: AgentModelCosts,
{
    #[tracing::instrument(
        name = "team_agents.mailbox",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref())),
        err
    )]
    async fn mailbox(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentMailbox, TeamAgentError> {
        let record = self.team_agent(&receipt, agent).await?;
        self.mailboxes.mailbox(&record.user_id).await
    }

    #[tracing::instrument(
        name = "team_agents.mail",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref()), message_count = tracing::field::Empty),
        err
    )]
    async fn mail(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        page: MailPageRequest,
    ) -> Result<TeamAgentMailPage, TeamAgentError> {
        let record = self.team_agent(&receipt, agent).await?;
        let list = self.mailboxes.messages(&record.user_id, &page).await?;
        tracing::Span::current().record("message_count", list.messages.len());
        Ok(TeamAgentMailPage {
            messages: list.messages.into_iter().map(Into::into).collect(),
            next_cursor: list.next_cursor,
        })
    }

    #[tracing::instrument(
        name = "team_agents.mail_message",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref())),
        err
    )]
    async fn mail_message(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<TeamAgentMail, TeamAgentError> {
        let record = self.team_agent(&receipt, agent).await?;
        self.mailboxes
            .message(&record.user_id, message_id)
            .await?
            .ok_or(TeamAgentError::MessageNotFound)
    }

    #[tracing::instrument(
        name = "team_agents.mail_index",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref()), first_page = after.is_none(), message_count = tracing::field::Empty),
        err
    )]
    async fn mail_index(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        after: Option<TeamAgentMailCursor>,
    ) -> Result<TeamAgentMailIndexPage, TeamAgentError> {
        let record = self.team_agent(&receipt, agent).await?;
        let page = self
            .mailboxes
            .index(&record.user_id, after.as_ref())
            .await?;
        tracing::Span::current().record("message_count", page.messages.len());
        Ok(page)
    }

    #[tracing::instrument(
        name = "team_agents.mail_entry",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref())),
        err
    )]
    async fn mail_entry(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<TeamAgentMailEntry, TeamAgentError> {
        let record = self.team_agent(&receipt, agent).await?;
        self.mailboxes
            .index_entry(&record.user_id, message_id)
            .await?
            .ok_or(TeamAgentError::MessageNotFound)
    }

    #[tracing::instrument(
        name = "team_agents.costs",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, agent_user_id = %agent_credentials::telemetry_id(agent.as_ref()), month = tracing::field::Empty),
        err
    )]
    async fn costs(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        agent: &MacroUserIdStr<'_>,
        month: Option<CostMonth>,
    ) -> Result<TeamAgentCosts, TeamAgentError> {
        let record = self.team_agent(&receipt, agent).await?;
        let month = match month {
            Some(month) => month,
            None => CostMonth::containing(Utc::now())?,
        };
        tracing::Span::current().record("month", month.label());
        let (start, end) = month.bounds();
        let model = self
            .costs
            .daily_model_cost(&record.user_id, start, end)
            .await?;
        Ok(TeamAgentCosts::for_month(month, &model))
    }
}
