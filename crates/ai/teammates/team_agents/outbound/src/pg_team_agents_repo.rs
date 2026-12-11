//! Postgres adapter for agent teammate accounts.

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

use crate::pg_activity::ActivityKind;
use crate::pg_browser_proxies::POOL_LOCK;
use team_agents_core::activity::{Activity, ActivityLine};
use team_agents_core::admission::AgentAccountFacts;
use team_agents_core::browser_network::ProxyCountry;
use team_agents_core::models::{
    CreatedAccount, NewAgentAccount, PersonaSeed, TeamAgentManager, TeamAgentProfileChange,
    TeamAgentRecord, VoiceModel,
};
use team_agents_core::ports::{AgentAccounts, TeamAgentManagers, TeamAgentRepository};

#[cfg(test)]
mod test;

/// Role every self-serve account starts with, as at signup.
const SELF_SERVE_ROLE: &str = "self_serve";

/// Errors from the Postgres agent repository.
#[derive(Debug, thiserror::Error)]
pub enum PgTeamAgentsError {
    /// A query failed.
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// A stored user id is malformed; the value is not repeated.
    #[error("a stored user id is malformed")]
    MalformedUserId,
    /// A stored browser proxy country is not one the domain knows.
    #[error("a stored browser proxy country is malformed")]
    MalformedBrowserCountry,
    /// A stored status line is malformed; the line is not repeated.
    #[error("a stored agent status line is malformed")]
    MalformedActivity,
    /// The invite with this purchase key was taken back while this one
    /// waited on it; a retry starts afresh.
    #[error("the invite with this purchase key was taken back")]
    InviteTakenBack,
}

/// Agent teammate storage in MacroDB.
#[derive(Clone)]
pub struct PgTeamAgentsRepo {
    pool: PgPool,
}

impl PgTeamAgentsRepo {
    /// Build the repository on a pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl TeamAgentManagers for PgTeamAgentsRepo {
    type Err = PgTeamAgentsError;

    #[tracing::instrument(skip_all, err)]
    async fn manager(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentManager, PgTeamAgentsError> {
        let row = sqlx::query!(
            r#"SELECT member.user_id AS "manager?"
               FROM team_agents agent
               LEFT JOIN team_user member
                 ON member.team_id = agent.team_id AND member.user_id = agent.created_by
               WHERE agent.user_id = $1"#,
            user.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(match row {
            None => TeamAgentManager::NotATeammate,
            Some(row) => match row.manager {
                None => TeamAgentManager::Unmanaged,
                Some(manager) => TeamAgentManager::ManagedBy(user_id(manager)?),
            },
        })
    }

    #[tracing::instrument(skip_all, err)]
    async fn managed_by(
        &self,
        manager: &MacroUserIdStr<'_>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, PgTeamAgentsError> {
        sqlx::query_scalar!(
            r#"SELECT agent.user_id
               FROM team_agents agent
               JOIN team_user member
                 ON member.team_id = agent.team_id AND member.user_id = agent.created_by
               WHERE agent.created_by = $1"#,
            manager.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(user_id)
        .collect()
    }
}

fn user_id(raw: String) -> Result<MacroUserIdStr<'static>, PgTeamAgentsError> {
    MacroUserIdStr::parse_from_str(&raw)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| PgTeamAgentsError::MalformedUserId)
}

struct AgentRow {
    user_id: String,
    team_id: Uuid,
    created_by: Option<String>,
    persona_seed: sqlx::types::Json<PersonaSeed>,
    created_at: DateTime<Utc>,
    first_online_at: Option<DateTime<Utc>>,
    browser_proxy_country: String,
    activity_line: Option<String>,
    activity_kind: Option<ActivityKind>,
    activity_at: Option<DateTime<Utc>>,
    activity_listening_until: Option<DateTime<Utc>>,
}

/// The agent's stored status line, from the columns of its left-joined
/// row: all of them or none.
fn stored_activity(
    line: Option<String>,
    kind: Option<ActivityKind>,
    at: Option<DateTime<Utc>>,
    listening_until: Option<DateTime<Utc>>,
) -> Result<Option<Activity>, PgTeamAgentsError> {
    match (line, kind, at) {
        (None, None, None) => Ok(None),
        (Some(line), Some(kind), Some(at)) => Ok(Some(Activity {
            line: ActivityLine::try_new(&line).map_err(|_| PgTeamAgentsError::MalformedActivity)?,
            kind: kind.into(),
            at,
            listening_until,
        })),
        _ => Err(PgTeamAgentsError::MalformedActivity),
    }
}

impl TryFrom<AgentRow> for TeamAgentRecord {
    type Error = PgTeamAgentsError;

    fn try_from(row: AgentRow) -> Result<Self, Self::Error> {
        Ok(TeamAgentRecord {
            user_id: user_id(row.user_id)?,
            team_id: row.team_id,
            created_by: row.created_by.map(user_id).transpose()?,
            persona_seed: row.persona_seed.0,
            created_at: row.created_at,
            first_online_at: row.first_online_at,
            browser_country: row
                .browser_proxy_country
                .parse::<ProxyCountry>()
                .map_err(|_| PgTeamAgentsError::MalformedBrowserCountry)?,
            activity: stored_activity(
                row.activity_line,
                row.activity_kind,
                row.activity_at,
                row.activity_listening_until,
            )?,
        })
    }
}

impl TeamAgentRepository for PgTeamAgentsRepo {
    type Err = PgTeamAgentsError;

    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(account.user_id.as_ref())), err)]
    async fn create_account(&self, account: &NewAgentAccount) -> Result<CreatedAccount, Self::Err> {
        match self.try_create_account(account).await {
            // The first invite with this key was undone while this one waited
            // on it, so the key is free again: invite afresh, once.
            Err(PgTeamAgentsError::InviteTakenBack) => self.try_create_account(account).await,
            outcome => outcome,
        }
    }

    #[tracing::instrument(skip_all, err)]
    async fn delete_account(&self, user_id: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        // Deleting macro_user cascades to "User" and everything keyed on it,
        // including the team membership, the team_agents row and agent_repos.
        // Under the proxy pool's lock: the cascade ends the agent's lease, and
        // the pool's writers take a proxy's row before its teammate's.
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SELECT pg_advisory_xact_lock($1)", POOL_LOCK)
            .execute(&mut *transaction)
            .await?;
        sqlx::query!(
            r#"
            DELETE FROM macro_user
            WHERE id = (SELECT macro_user_id FROM "User" WHERE id = $1)
            "#,
            user_id.as_ref(),
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;

        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn remove_seat(&self, user_id: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        // One statement: the seat goes and the account reads as deactivated
        // together. A repeat keeps the first deactivation time. Under the
        // proxy pool's lock, as `delete_account`.
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SELECT pg_advisory_xact_lock($1)", POOL_LOCK)
            .execute(&mut *transaction)
            .await?;
        sqlx::query!(
            r#"
            WITH seat AS (DELETE FROM team_agents WHERE user_id = $1)
            UPDATE "User" SET "deactivatedAt" = COALESCE("deactivatedAt", now())
            WHERE id = $1
            "#,
            user_id.as_ref()
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;

        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn get(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamAgentRecord>, Self::Err> {
        let row = sqlx::query_as!(
            AgentRow,
            r#"
            SELECT agent.user_id, agent.team_id, agent.created_by,
                   agent.persona_seed AS "persona_seed: sqlx::types::Json<PersonaSeed>",
                   agent.created_at, agent.first_online_at, agent.browser_proxy_country,
                   activity.line AS "activity_line?",
                   activity.kind AS "activity_kind?: ActivityKind",
                   activity.updated_at AS "activity_at?",
                   activity.listening_until AS "activity_listening_until?"
            FROM team_agents agent
            LEFT JOIN team_agent_activity activity ON activity.user_id = agent.user_id
            WHERE agent.user_id = $1
            "#,
            user_id.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(TeamAgentRecord::try_from).transpose()
    }

    #[tracing::instrument(skip_all, err)]
    async fn list_for_team(&self, team_id: Uuid) -> Result<Vec<TeamAgentRecord>, Self::Err> {
        let rows = sqlx::query_as!(
            AgentRow,
            r#"
            SELECT agent.user_id, agent.team_id, agent.created_by,
                   agent.persona_seed AS "persona_seed: sqlx::types::Json<PersonaSeed>",
                   agent.created_at, agent.first_online_at, agent.browser_proxy_country,
                   activity.line AS "activity_line?",
                   activity.kind AS "activity_kind?: ActivityKind",
                   activity.updated_at AS "activity_at?",
                   activity.listening_until AS "activity_listening_until?"
            FROM team_agents agent
            LEFT JOIN team_agent_activity activity ON activity.user_id = agent.user_id
            WHERE agent.team_id = $1
            ORDER BY agent.created_at, agent.user_id
            "#,
            team_id,
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TeamAgentRecord::try_from).collect()
    }

    #[tracing::instrument(skip_all, fields(%team_id), err)]
    async fn update_profile(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        change: &TeamAgentProfileChange,
    ) -> Result<bool, Self::Err> {
        let name = change.name.as_ref().map(|name| name.as_str());
        let portrait = change
            .picture
            .as_ref()
            .and_then(|picture| picture.portrait)
            .map(sqlx::types::Json);
        let mut transaction = self.pool.begin().await?;

        // The seed holds what the agent's repository is created from and
        // what the list shows; only the keys that change are replaced. A new
        // picture drops the old portrait, then stores its own if it has one.
        let seat = sqlx::query_scalar!(
            r#"
            UPDATE team_agents
            SET persona_seed = CASE WHEN $5 THEN persona_seed - 'portrait' ELSE persona_seed END
                || jsonb_strip_nulls(jsonb_build_object(
                    'name', $3::text,
                    'job_description', $4::text,
                    'portrait', $6::jsonb,
                    'voice', $7::text
                ))
            WHERE user_id = $1 AND team_id = $2
            RETURNING user_id
            "#,
            user_id.as_ref(),
            team_id,
            name,
            change.job_description.as_deref(),
            change.picture.is_some(),
            portrait as _,
            change.voice.as_ref().map(VoiceModel::as_str),
        )
        .fetch_optional(&mut *transaction)
        .await?;
        if seat.is_none() {
            transaction.rollback().await?;
            return Ok(false);
        }

        // Where Macro reads a person's name, as the invite wrote it.
        if let Some(name) = name {
            sqlx::query!(
                r#"
                WITH account AS (
                    UPDATE "User" SET name = $2::text, "firstName" = $2::text
                    WHERE id = $1
                    RETURNING macro_user_id
                )
                UPDATE macro_user_info info SET first_name = $2::text
                FROM account
                WHERE info.macro_user_id = account.macro_user_id
                "#,
                user_id.as_ref(),
                name,
            )
            .execute(&mut *transaction)
            .await?;
        }

        if let Some(picture) = &change.picture {
            sqlx::query!(
                r#"
                UPDATE macro_user_info SET profile_picture = $2
                WHERE macro_user_id = (SELECT macro_user_id FROM "User" WHERE id = $1)
                "#,
                user_id.as_ref(),
                picture.url.as_deref(),
            )
            .execute(&mut *transaction)
            .await?;
        }

        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(skip_all, err)]
    async fn mark_online(&self, user_id: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE team_agents SET first_online_at = now()
            WHERE user_id = $1 AND first_online_at IS NULL
            "#,
            user_id.as_ref(),
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    #[tracing::instrument(skip_all, fields(browser_proxy_country = %country), err)]
    async fn set_browser_country(
        &self,
        user_id: &MacroUserIdStr<'_>,
        country: ProxyCountry,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            "UPDATE team_agents SET browser_proxy_country = $2 WHERE user_id = $1",
            user_id.as_ref(),
            country.to_string(),
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}

impl AgentAccounts for PgTeamAgentsRepo {
    type Err = PgTeamAgentsError;

    #[tracing::instrument(skip_all, err)]
    async fn account_facts(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<AgentAccountFacts>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT ta.team_id,
                   agent."isAgent" AS is_agent,
                   EXISTS (
                       SELECT 1 FROM team_user tu
                       WHERE tu.team_id = ta.team_id AND tu.user_id = ta.user_id
                   ) AS "member!",
                   creator.id AS "created_by?",
                   COALESCE(creator."isAgent", FALSE) AS "created_by_is_agent!"
            FROM team_agents ta
            JOIN "User" agent ON agent.id = ta.user_id
            LEFT JOIN "User" creator ON creator.id = ta.created_by
            WHERE ta.user_id = $1
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(|row| {
            Ok(AgentAccountFacts {
                team_id: row.team_id,
                is_agent: row.is_agent,
                member: row.member,
                created_by: row.created_by.map(user_id).transpose()?,
                created_by_is_agent: row.created_by_is_agent,
            })
        })
        .transpose()
    }
}

impl PgTeamAgentsRepo {
    /// One attempt at [`TeamAgentRepository::create_account`].
    async fn try_create_account(
        &self,
        account: &NewAgentAccount,
    ) -> Result<CreatedAccount, PgTeamAgentsError> {
        let macro_user_id = Uuid::now_v7();
        // Agents never pay or sign in; the placeholder keeps the column unique.
        let stripe_customer_id = format!("cus_agent_{macro_user_id}");
        let mut transaction = self.pool.begin().await?;

        sqlx::query!(
            r#"
            INSERT INTO macro_user (id, username, email, stripe_customer_id)
            VALUES ($1, $2, $3, $4)
            "#,
            macro_user_id,
            account.user_id.as_ref(),
            account.email,
            stripe_customer_id,
        )
        .execute(&mut *transaction)
        .await?;

        sqlx::query!(
            r#"
            INSERT INTO macro_user_email_verification (macro_user_id, email, is_verified)
            VALUES ($1, $2, true)
            "#,
            macro_user_id,
            account.email,
        )
        .execute(&mut *transaction)
        .await?;

        sqlx::query!(
            r#"
            INSERT INTO macro_user_info (macro_user_id, first_name, profile_picture)
            VALUES ($1, $2, $3)
            "#,
            macro_user_id,
            account.name.as_str(),
            account.avatar_url,
        )
        .execute(&mut *transaction)
        .await?;

        sqlx::query!(
            r#"
            INSERT INTO "User" (id, email, name, "firstName", macro_user_id, "isAgent")
            VALUES ($1, $2, $3, $4, $5, TRUE)
            "#,
            account.user_id.as_ref(),
            account.email,
            account.name.as_str(),
            account.name.as_str(),
            macro_user_id,
        )
        .execute(&mut *transaction)
        .await?;

        sqlx::query!(
            r#"
            INSERT INTO "RolesOnUsers" ("userId", "roleId")
            VALUES ($1, $2)
            "#,
            account.user_id.as_ref(),
            SELF_SERVE_ROLE,
        )
        .execute(&mut *transaction)
        .await?;

        // Waits for a concurrent insert of the same key, then skips the row
        // if that one committed.
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO team_agents (user_id, team_id, created_by, persona_seed, purchase_key)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (team_id, purchase_key) DO NOTHING
            RETURNING user_id
            "#,
            account.user_id.as_ref(),
            account.team_id,
            account.created_by.as_ref(),
            sqlx::types::Json(&account.persona_seed) as _,
            account.purchase_key.as_str(),
        )
        .fetch_optional(&mut *transaction)
        .await?;

        if inserted.is_none() {
            transaction.rollback().await?;
            let existing = sqlx::query_as!(
                AgentRow,
                r#"
                SELECT agent.user_id, agent.team_id, agent.created_by,
                       agent.persona_seed AS "persona_seed: sqlx::types::Json<PersonaSeed>",
                       agent.created_at, agent.first_online_at, agent.browser_proxy_country,
                       activity.line AS "activity_line?",
                       activity.kind AS "activity_kind?: ActivityKind",
                       activity.updated_at AS "activity_at?",
                   activity.listening_until AS "activity_listening_until?"
                FROM team_agents agent
                LEFT JOIN team_agent_activity activity ON activity.user_id = agent.user_id
                WHERE agent.team_id = $1 AND agent.purchase_key = $2
                "#,
                account.team_id,
                account.purchase_key.as_str(),
            )
            .fetch_optional(&self.pool)
            .await?
            // The first invite failed and was taken back in between.
            .ok_or(PgTeamAgentsError::InviteTakenBack)?;
            return Ok(CreatedAccount::AlreadyInvited(Box::new(
                existing.try_into()?,
            )));
        }

        transaction.commit().await?;

        Ok(CreatedAccount::Created)
    }
}

impl team_agents_core::agent_admin::AgentDirectory for PgTeamAgentsRepo {
    type Err = PgTeamAgentsError;

    #[tracing::instrument(skip_all, err)]
    async fn invited_by(
        &self,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<Vec<TeamAgentRecord>, Self::Err> {
        let rows = sqlx::query_as!(
            AgentRow,
            r#"
            SELECT agent.user_id, agent.team_id, agent.created_by,
                   agent.persona_seed AS "persona_seed: sqlx::types::Json<PersonaSeed>",
                   agent.created_at, agent.first_online_at, agent.browser_proxy_country,
                   activity.line AS "activity_line?",
                   activity.kind AS "activity_kind?: ActivityKind",
                   activity.updated_at AS "activity_at?",
                   activity.listening_until AS "activity_listening_until?"
            FROM team_agents agent
            LEFT JOIN team_agent_activity activity ON activity.user_id = agent.user_id
            WHERE agent.created_by = $1
            ORDER BY agent.created_at, agent.user_id
            "#,
            owner.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TeamAgentRecord::try_from).collect()
    }
}
