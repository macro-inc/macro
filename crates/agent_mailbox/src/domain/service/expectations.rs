//! The agent saying which mail it expects, so automated mail from that
//! domain wakes it ([`crate::domain::expectations`]).

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use super::{AgentMailboxService, internal};
use crate::domain::expectations::{
    ExpectedDomain, MAX_EXPECTATION, MAX_OPEN_EXPECTATIONS, MailExpectation,
};
use crate::domain::models::AgentMailboxError;
use crate::domain::ports::{
    AgentDirectory, AgentMailboxRepository, MailChanges, MailProvider, TeammatesRollout,
};

impl<Repository, Provider, Directory, Rollout, Changes>
    AgentMailboxService<Repository, Provider, Directory, Rollout, Changes>
where
    Repository: AgentMailboxRepository,
    Provider: MailProvider,
    Directory: AgentDirectory,
    Rollout: TeammatesRollout,
    Changes: MailChanges,
{
    /// Expect mail from `from_domain` (or a subdomain of it) until `until`,
    /// at most [`MAX_EXPECTATION`] from now: automated mail from it wakes the
    /// agent meanwhile. Safe to repeat; a repeat never shortens the wait.
    #[tracing::instrument(
        name = "agent_mailbox.expect",
        skip_all,
        fields(expectation.from_domain, expectation.until),
        err
    )]
    pub async fn expect(
        &self,
        agent: &MacroUserIdStr<'_>,
        from_domain: &str,
        until: DateTime<Utc>,
    ) -> Result<MailExpectation, AgentMailboxError> {
        let from_domain = ExpectedDomain::parse(from_domain)
            .map_err(|error| AgentMailboxError::Invalid(error.to_string()))?;
        let now = Utc::now();
        if until <= now {
            return Err(AgentMailboxError::Invalid(
                "until must be in the future".to_owned(),
            ));
        }
        let expectation = MailExpectation {
            from_domain,
            until: until.min(now + MAX_EXPECTATION),
        };
        let span = tracing::Span::current();
        span.record("expectation.from_domain", expectation.from_domain.as_str());

        self.ensure(agent).await?;
        let until = self
            .repository
            .expect_mail(agent, &expectation, MAX_OPEN_EXPECTATIONS)
            .await
            .map_err(internal)?
            .ok_or(AgentMailboxError::TooManyExpectations)?;
        span.record("expectation.until", tracing::field::display(until));
        Ok(MailExpectation {
            from_domain: expectation.from_domain,
            until,
        })
    }
}
