//! Client for the internal API, for services that create and delete agents.

use std::time::Duration;

use macro_authorization::INTERNAL_API_KEY_HEADER;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::StatusCode;
use uuid::Uuid;

use crate::api::{
    AgentsResponse, CreateRepoRequest, CreatedRepoResponse, EnsureRepoRequest, SetVoiceRequest,
};
use crate::domain::migrations::service::{AskOutcome, CatalogEntry};
use crate::domain::migrations::{IndexedMigration, MigrationNumber};
use crate::domain::models::RepoToken;
use crate::domain::template::PersonaSeed;
use crate::domain::voice::VoiceConfig;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Errors from [`AgentGitClient`].
#[derive(Debug, thiserror::Error)]
pub enum AgentGitClientError {
    /// The request did not complete.
    #[error("agent git request failed: {0}")]
    Request(#[from] reqwest::Error),
    /// Internal credentials must be nonempty HTTP header values.
    #[error("the internal agent git credential is invalid")]
    InvalidInternalCredential,
    /// The agent already has a repo for another team.
    #[error("the agent's repo belongs to another team")]
    TeamMismatch,
    /// Any other non-success status.
    #[error("agent git service answered {status}: {body}")]
    Status {
        /// The status.
        status: StatusCode,
        /// The response body.
        body: String,
    },
}

/// Calls `agent_git_service`'s internal API.
#[derive(Clone)]
pub struct AgentGitClient {
    http: reqwest::Client,
    base_url: String,
    internal_api_key: reqwest::header::HeaderValue,
}

impl AgentGitClient {
    /// `base_url` is `AgentGitServiceUrl` (no trailing slash).
    pub fn new(base_url: String, internal_api_key: String) -> Result<Self, AgentGitClientError> {
        if internal_api_key.is_empty() {
            return Err(AgentGitClientError::InvalidInternalCredential);
        }
        let mut internal_api_key = reqwest::header::HeaderValue::from_str(&internal_api_key)
            .map_err(|_| AgentGitClientError::InvalidInternalCredential)?;
        internal_api_key.set_sensitive(true);
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()?;

        Ok(Self {
            http,
            base_url,
            internal_api_key,
        })
    }

    fn headers(&self) -> reqwest::header::HeaderMap {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        headers
    }

    async fn checked(
        response: reqwest::Response,
    ) -> Result<reqwest::Response, AgentGitClientError> {
        let status = response.status();

        if status.is_success() {
            return Ok(response);
        }
        if status == StatusCode::CONFLICT {
            return Err(AgentGitClientError::TeamMismatch);
        }

        Err(AgentGitClientError::Status {
            status,
            body: response.text().await?,
        })
    }

    /// Create the agent's repo, or re-key it (same team). The token in the
    /// response is the only copy; earlier tokens stop working.
    #[tracing::instrument(skip_all, err)]
    pub async fn create_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
        team_id: Uuid,
        seed: PersonaSeed,
    ) -> Result<CreatedRepoResponse, AgentGitClientError> {
        let response = self
            .http
            .post(format!("{}/internal/repos", self.base_url))
            .headers(self.headers())
            .header(INTERNAL_API_KEY_HEADER, &self.internal_api_key)
            .json(&CreateRepoRequest {
                agent_user_id,
                team_id,
                seed,
            })
            .send()
            .await?;

        Ok(Self::checked(response).await?.json().await?)
    }

    /// Recover the repo without replacing its live token.
    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), %team_id), err)]
    pub async fn ensure_repo(
        &self,
        agent_user_id: MacroUserIdStr<'static>,
        team_id: Uuid,
        seed: PersonaSeed,
        token: &RepoToken,
    ) -> Result<CreatedRepoResponse, AgentGitClientError> {
        let response = self
            .http
            .post(format!("{}/internal/repos/ensure", self.base_url))
            .headers(self.headers())
            .header(INTERNAL_API_KEY_HEADER, &self.internal_api_key)
            .json(&EnsureRepoRequest {
                repo: CreateRepoRequest {
                    agent_user_id,
                    team_id,
                    seed,
                },
                token: token.clone(),
            })
            .send()
            .await?;
        Ok(Self::checked(response).await?.json().await?)
    }

    /// The voice committed in the agent's repo; `None` when the repo has no
    /// valid `config/voice.json`. The caller authorized `team_id`.
    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), %team_id), err)]
    pub async fn voice(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
    ) -> Result<Option<VoiceConfig>, AgentGitClientError> {
        let response = self
            .http
            .get(format!(
                "{}?teamId={team_id}",
                self.voice_url(agent_user_id)
            ))
            .headers(self.headers())
            .header(INTERNAL_API_KEY_HEADER, &self.internal_api_key)
            .send()
            .await?;

        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        Ok(Some(Self::checked(response).await?.json().await?))
    }

    /// Commit a voice to the agent's repo. The caller authorized `team_id`.
    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), %team_id), err)]
    pub async fn set_voice(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        team_id: Uuid,
        voice: VoiceConfig,
    ) -> Result<(), AgentGitClientError> {
        let response = self
            .http
            .put(self.voice_url(agent_user_id))
            .headers(self.headers())
            .header(INTERNAL_API_KEY_HEADER, &self.internal_api_key)
            .json(&SetVoiceRequest { team_id, voice })
            .send()
            .await?;

        Self::checked(response).await?;
        Ok(())
    }

    fn voice_url(&self, agent_user_id: &MacroUserIdStr<'_>) -> String {
        format!(
            "{}/internal/repos/{}/voice",
            self.base_url,
            urlencoding::encode(agent_user_id.as_ref())
        )
    }

    /// Delete the agent's repo. Idempotent.
    #[tracing::instrument(skip_all, err)]
    pub async fn delete_repo(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<(), AgentGitClientError> {
        let response = self
            .http
            .delete(format!(
                "{}/internal/repos/{}",
                self.base_url,
                urlencoding::encode(agent_user_id.as_ref())
            ))
            .headers(self.headers())
            .header(INTERNAL_API_KEY_HEADER, &self.internal_api_key)
            .send()
            .await?;

        Self::checked(response).await?;
        Ok(())
    }

    /// Any non-success status as [`AgentGitClientError::Status`], with its
    /// text (the migration routes' 409 is not a team mismatch).
    async fn succeeded(
        response: reqwest::Response,
    ) -> Result<reqwest::Response, AgentGitClientError> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        Err(AgentGitClientError::Status {
            status,
            body: response.text().await?,
        })
    }

    async fn internal_get<Answer: serde::de::DeserializeOwned>(
        &self,
        path: String,
    ) -> Result<Answer, AgentGitClientError> {
        let response = self
            .http
            .get(format!("{}{path}", self.base_url))
            .headers(self.headers())
            .header(INTERNAL_API_KEY_HEADER, &self.internal_api_key)
            .send()
            .await?;
        Ok(Self::succeeded(response).await?.json().await?)
    }

    async fn internal_post<Answer: serde::de::DeserializeOwned>(
        &self,
        path: String,
    ) -> Result<Answer, AgentGitClientError> {
        let response = self
            .http
            .post(format!("{}{path}", self.base_url))
            .headers(self.headers())
            .header(INTERNAL_API_KEY_HEADER, &self.internal_api_key)
            .send()
            .await?;
        Ok(Self::succeeded(response).await?.json().await?)
    }

    fn migrations_path(agent_user_id: &MacroUserIdStr<'_>) -> String {
        format!(
            "/internal/repos/{}/migrations",
            urlencoding::encode(agent_user_id.as_ref())
        )
    }

    /// The brain migrations the service's build carries.
    #[tracing::instrument(skip_all, err)]
    pub async fn migration_catalog(&self) -> Result<Vec<CatalogEntry>, AgentGitClientError> {
        self.internal_get("/internal/brain-migrations".to_owned())
            .await
    }

    /// One brain's migration rows.
    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref())), err)]
    pub async fn migrations(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<IndexedMigration>, AgentGitClientError> {
        self.internal_get(Self::migrations_path(agent_user_id))
            .await
    }

    /// Ask the teammate to run a migration.
    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), migration = number.get()), err)]
    pub async fn request_migration(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        number: MigrationNumber,
    ) -> Result<AskOutcome, AgentGitClientError> {
        self.internal_post(format!(
            "{}/{}/request",
            Self::migrations_path(agent_user_id),
            number.get()
        ))
        .await
    }

    /// Ask again, while the teammate hasn't answered.
    #[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(agent_user_id.as_ref()), migration = number.get()), err)]
    pub async fn remind_migration(
        &self,
        agent_user_id: &MacroUserIdStr<'_>,
        number: MigrationNumber,
    ) -> Result<AskOutcome, AgentGitClientError> {
        self.internal_post(format!(
            "{}/{}/remind",
            Self::migrations_path(agent_user_id),
            number.get()
        ))
        .await
    }

    /// Up to `limit` agents never asked for `number`.
    #[tracing::instrument(skip_all, fields(migration = number.get()), err)]
    pub async fn unasked_for_migration(
        &self,
        number: MigrationNumber,
        limit: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AgentGitClientError> {
        let answer: AgentsResponse = self
            .internal_get(format!(
                "/internal/brain-migrations/{}/unasked?limit={limit}",
                number.get()
            ))
            .await?;
        Ok(answer.agents)
    }

    /// Up to `limit` agents asked for `number` at least `older_than_seconds`
    /// ago that haven't answered.
    #[tracing::instrument(skip_all, fields(migration = number.get()), err)]
    pub async fn waiting_on_migration(
        &self,
        number: MigrationNumber,
        older_than_seconds: u32,
        limit: u32,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AgentGitClientError> {
        let answer: AgentsResponse = self
            .internal_get(format!(
                "/internal/brain-migrations/{}/waiting?olderThanSeconds={older_than_seconds}&limit={limit}",
                number.get()
            ))
            .await?;
        Ok(answer.agents)
    }
}
