//! PostgreSQL implementation of the AccessRepository trait.

use crate::sql_types::AccessLevel;
pub(crate) mod queries;

pub use queries::agent_session_access::accessible_session_ids;
pub use queries::email_thread_shares::{
    SharedEmailThread, project_email_threads, project_shared_email_threads, shared_email_threads,
};
pub use queries::{SourceIds, get_team_scope_source_ids, get_user_source_ids};

#[cfg(test)]
mod test;

use bot_id::BotIdStr;
use entity_access_core::telemetry::{record_source_ids, span_count};
use entity_access_core::{
    models::{
        AccessError, AccessLevel as DomainAccessLevel, AgentSessionParent, BotId, CallChannelInfo,
        ChannelRoleResult, CheckFailure, CrmEntityAccess, EmailThreadsAccess, EntityAudience,
        EntityType, ImportAccess, UserTeamInfo,
    },
    ports::AccessRepository,
};
use macro_user_id::cowlike::CowLike;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr};
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

/// Most documents one batched access statement checks. A project's tasks are
/// checked together; this bounds the work and the id arrays of each statement.
const DOCUMENTS_PER_ACCESS_STATEMENT: usize = 1_000;

/// PostgreSQL-backed implementation of [`AccessRepository`].
///
/// Contains all SQL queries directly - no external crate dependencies.
#[derive(Clone)]
pub struct PgAccessRepository {
    pool: PgPool,
}

impl PgAccessRepository {
    /// Create a new PostgreSQL access repository.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl entity_access_core::ports::UserSourceIds for PgAccessRepository {
    fn user_source_ids<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'a>,
    ) -> futures::future::BoxFuture<'a, Result<Vec<String>, rootcause::Report>> {
        Box::pin(async move {
            get_user_source_ids(&self.pool, Some(user_id))
                .await
                .map(|source_ids| source_ids.0)
                .map_err(|e| rootcause::report!(e).into_dynamic())
        })
    }
}

fn foreign_entity_source_pairs(
    user_id: &MacroUserId<Lowercase<'_>>,
    user_team: Option<UserTeamInfo>,
) -> (Vec<String>, Vec<String>) {
    let mut source_ids = vec![user_id.as_ref().to_string()];
    let mut source_auth_entities = vec!["user".to_string()];

    if let Some(user_team) = user_team {
        source_ids.push(user_team.team_id.to_string());
        source_auth_entities.push("team".to_string());
    }

    (source_ids, source_auth_entities)
}

fn team_foreign_entity_source_pairs(
    team_id: Uuid,
    bot_principal: &str,
) -> (Vec<String>, Vec<String>) {
    (
        vec![team_id.to_string(), bot_principal.to_string()],
        vec!["team".to_string(), "user".to_string()],
    )
}

/// The viewer's source ids, counted on the calling check's span: every
/// statement that follows binds the whole list, so its length predicts the
/// check's cost.
async fn user_source_ids(
    pool: &PgPool,
    user_id: Option<&MacroUserId<Lowercase<'_>>>,
) -> Result<SourceIds, AccessError> {
    let source_ids = queries::get_user_source_ids(pool, user_id)
        .await
        .map_err(anyhow_access_error)?;
    record_source_ids(source_ids.0.len());
    Ok(source_ids)
}

/// A team-scoped bot's source ids, counted like [`user_source_ids`].
async fn team_scope_source_ids(
    pool: &PgPool,
    bot_principal: &BotIdStr<'_>,
    team_id: &Uuid,
) -> Result<SourceIds, AccessError> {
    let source_ids = queries::get_team_scope_source_ids(pool, bot_principal, team_id)
        .await
        .map_err(anyhow_access_error)?;
    record_source_ids(source_ids.0.len());
    Ok(source_ids)
}

impl AccessRepository for PgAccessRepository {
    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_document_access(
        &self,
        document_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        let Ok(document_uuid) = document_id.parse::<Uuid>() else {
            return queries::document_access::get_legacy_document_access(
                &self.pool,
                document_id,
                &source_ids,
                user_id,
            )
            .await
            .map_err(access_error);
        };
        queries::document_access::get_document_access(
            &self.pool,
            &document_uuid,
            &source_ids,
            user_id,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(
        err,
        skip_all,
        fields(document_count = document_ids.len(), source_id_count = tracing::field::Empty)
    )]
    async fn get_documents_access(
        &self,
        document_ids: &[String],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<HashMap<String, DomainAccessLevel>, AccessError> {
        let mut levels = HashMap::with_capacity(document_ids.len());
        if document_ids.is_empty() {
            return Ok(levels);
        }
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        // The ids `get_document_access` would parse as UUIDs share one
        // statement per batch; the rest take its legacy path, one at a time.
        let mut by_uuid: HashMap<Uuid, Vec<&String>> = HashMap::new();
        let mut legacy = Vec::new();
        for document_id in document_ids {
            match document_id.parse::<Uuid>() {
                Ok(id) => by_uuid.entry(id).or_default().push(document_id),
                Err(_) => legacy.push(document_id),
            }
        }
        let mut uuids: Vec<Uuid> = by_uuid.keys().copied().collect();
        uuids.sort_unstable();
        for batch in uuids.chunks(DOCUMENTS_PER_ACCESS_STATEMENT) {
            let found = queries::document_access::get_documents_access(
                &self.pool,
                batch,
                &source_ids,
                user_id,
            )
            .await
            .map_err(access_error)?;
            for (id, level) in found {
                for document_id in by_uuid.get(&id).into_iter().flatten() {
                    levels.insert((*document_id).clone(), level);
                }
            }
        }
        for document_id in legacy {
            if let Some(level) = queries::document_access::get_legacy_document_access(
                &self.pool,
                document_id,
                &source_ids,
                Some(user_id),
            )
            .await
            .map_err(access_error)?
            {
                levels.insert(document_id.clone(), level);
            }
        }
        Ok(levels)
    }

    #[tracing::instrument(
        err,
        skip(self, user_id, entities),
        fields(entity_count = entities.len(), source_id_count = tracing::field::Empty)
    )]
    async fn get_entities_share_provenance(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entities: &[(Uuid, EntityType)],
    ) -> Result<Vec<entity_access_core::models::EntityShareProvenance>, AccessError> {
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        queries::share_provenance::get_entities_share_provenance(
            &self.pool,
            user_id,
            &source_ids,
            entities,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, viewer))]
    async fn get_outside_team_people(
        &self,
        viewer: &MacroUserId<Lowercase<'_>>,
        entity_id: Uuid,
        entity_type: EntityType,
        limit: u8,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        queries::outside_team_people::get_outside_team_people(
            &self.pool,
            viewer,
            entity_id,
            entity_type,
            limit,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_chat_access(
        &self,
        chat_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let chat_uuid = chat_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid chat ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::chat_access::get_chat_access(&self.pool, &chat_uuid, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_project_access(
        &self,
        project_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let project_uuid = project_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid project ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::project_access::get_project_access(&self.pool, &project_uuid, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_thread_access(
        &self,
        thread_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let thread_uuid = thread_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid thread ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::thread_access::get_thread_access(&self.pool, &thread_uuid, &source_ids, user_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(
        name = "entity_access.threads_access",
        err,
        skip_all,
        fields(
            thread_count = thread_ids.len(),
            allowed_count = tracing::field::Empty,
            failed_count = tracing::field::Empty,
            source_id_count = tracing::field::Empty,
        )
    )]
    async fn get_threads_access(
        &self,
        thread_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<EmailThreadsAccess, AccessError> {
        if thread_ids.is_empty() {
            return Ok(EmailThreadsAccess::default());
        }
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        let access = queries::thread_access::get_threads_access(
            &self.pool,
            thread_ids,
            &source_ids,
            user_id,
        )
        .await;
        let span = tracing::Span::current();
        span.record("allowed_count", span_count(access.levels.len()));
        span.record("failed_count", span_count(access.failed.len()));
        Ok(access)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_calendar_event_access(
        &self,
        event_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let event_id = event_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid calendar event ID format"))?;
        let Some(user_id) = user_id else {
            return Ok(None);
        };
        let user_id = user_id.as_ref();
        // A channel share reaches current participants only, and only while
        // the event is live and not marked private or confidential: the grant
        // records that someone shared it, not that its details may outlive the
        // owner's later decision to hide them.
        let access = sqlx::query!(
            r#"
            SELECT
                event.owner_id = $2 AS "is_owner!",
                EXISTS (
                    SELECT 1
                    FROM macro_user_links link
                    WHERE link.link_id = event.source_link_id
                      AND link.primary_macro_id = $2
                ) AS "is_linked!",
                (
                    event.status <> 'cancelled'
                    AND event.visibility IN ('default', 'public')
                    AND EXISTS (
                        SELECT 1
                        FROM entity_access grant_row
                        JOIN comms_channel_participants participant
                          ON participant.channel_id::text = grant_row.source_id
                         AND participant.user_id = $2
                         AND participant.left_at IS NULL
                        WHERE grant_row.entity_id = event.id
                          AND grant_row.entity_type = 'calendar_event'
                          AND grant_row.source_type = 'channel'
                    )
                ) AS "is_channel_shared!"
            FROM calendar_events event
            WHERE event.id = $1
            "#,
            event_id,
            user_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(access_error)?;

        Ok(access.and_then(|access| {
            if access.is_owner {
                Some(DomainAccessLevel::Owner)
            } else if access.is_linked {
                Some(DomainAccessLevel::Edit)
            } else if access.is_channel_shared {
                Some(DomainAccessLevel::View)
            } else {
                None
            }
        }))
    }

    #[tracing::instrument(err, skip(self, thread_ids, user_id))]
    async fn get_owned_email_thread_ids(
        &self,
        thread_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<Uuid>, AccessError> {
        queries::thread_access::get_owned_email_thread_ids(&self.pool, thread_ids, user_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_call_access(
        &self,
        call_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let call_uuid = call_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid call ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::call_access::get_call_access(&self.pool, &call_uuid, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_agent_session_parent(
        &self,
        agent_session_id: &str,
    ) -> Result<Option<AgentSessionParent>, AccessError> {
        let session = agent_session_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid agent session ID format"))?;
        sqlx::query!(
            r#"SELECT m.parent_entity_type, m.parent_entity_id FROM agent_session s
               JOIN comms_messages m ON m.id = s.thread_id
               JOIN comms_message_threads t ON t.root_id = m.id
               WHERE s.id = $1 AND m.parent_entity_type IN ('document', 'call')
               AND t.deleted_at IS NULL"#,
            session,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(access_error)?
        .map(|parent| match parent.parent_entity_type.as_str() {
            "document" => Ok(AgentSessionParent::Document(parent.parent_entity_id)),
            "call" => parent
                .parent_entity_id
                .parse()
                .map(AgentSessionParent::Call)
                .map_err(|_| AccessError::internal("Agent session has an invalid call parent")),
            _ => Err(AccessError::internal(
                "Agent session has an unsupported parent",
            )),
        })
        .transpose()
    }

    #[tracing::instrument(err, skip(self))]
    async fn agent_session_exists(&self, agent_session_id: &str) -> Result<bool, AccessError> {
        let session = agent_session_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid agent session ID format"))?;
        sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM agent_session WHERE id = $1) AS "exists!""#,
            session,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_agent_session_access(
        &self,
        agent_session_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let agent_session_uuid = agent_session_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid agent session ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::agent_session_access::get_agent_session_access(
            &self.pool,
            &agent_session_uuid,
            &source_ids,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_initiative_access(
        &self,
        initiative_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let initiative_uuid = initiative_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid initiative ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::initiative_access::get_initiative_access(&self.pool, &initiative_uuid, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_pipeline_access(
        &self,
        id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let id = id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid pipeline ID"))?;
        let sources =
            queries::pipeline_access::user_sources(&self.pool, user_id.map(|user| user.as_ref()))
                .await
                .map_err(access_error)?;
        record_source_ids(sources.0.len());
        queries::pipeline_access::get_pipeline_access(&self.pool, id, &sources)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn list_pipeline_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<(Uuid, DomainAccessLevel)>, AccessError> {
        let sources = queries::pipeline_access::user_sources(&self.pool, Some(user_id.as_ref()))
            .await
            .map_err(access_error)?;
        record_source_ids(sources.0.len());
        queries::pipeline_access::list_pipeline_access(&self.pool, &sources)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip_all, fields(pipeline_count = span_count(ids.len()), source_id_count = tracing::field::Empty))]
    async fn get_pipelines_access(
        &self,
        ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<HashMap<Uuid, DomainAccessLevel>, AccessError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let sources = queries::pipeline_access::user_sources(&self.pool, Some(user_id.as_ref()))
            .await
            .map_err(access_error)?;
        record_source_ids(sources.0.len());
        queries::pipeline_access::get_pipelines_access(&self.pool, ids, &sources)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_database_access(
        &self,
        database_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let database_uuid = database_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid database ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::database_access::get_database_access(&self.pool, &database_uuid, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn list_database_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<(Uuid, DomainAccessLevel)>, AccessError> {
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        queries::database_access::list_database_access(&self.pool, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn list_form_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<(Uuid, DomainAccessLevel)>, AccessError> {
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        queries::form_access::list_form_access(&self.pool, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_form_access(
        &self,
        form_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let form_uuid = form_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid form ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::form_access::get_form_access(&self.pool, &form_uuid, &source_ids)
            .await
            .map_err(access_error)
    }

    /// Resolve ordinary shares on an external chat.
    async fn get_harness_access(
        &self,
        harness_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let harness_uuid = harness_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid harness ID format"))?;
        let Some(user_id) = user_id else {
            return Ok(None);
        };
        sqlx::query_scalar!(
            r#"SELECT harness_access_level($1, $2) AS "access_level?: AccessLevel""#,
            harness_uuid,
            user_id.as_ref(),
        )
        .fetch_one(&self.pool)
        .await
        .map(|value| value.map(DomainAccessLevel::from))
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_external_chat_access(
        &self,
        group_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let group_uuid = group_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid external chat ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::external_chat_access::get_external_chat_access(
            &self.pool,
            &group_uuid,
            &source_ids,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_database_row_access(
        &self,
        row_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let row_uuid = row_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid database row ID format"))?;
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::database_row_access::get_database_row_access(&self.pool, &row_uuid, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip_all, fields(source_id_count = tracing::field::Empty, row_count = span_count(row_ids.len())))]
    async fn get_database_rows_access(
        &self,
        row_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<std::collections::HashMap<Uuid, DomainAccessLevel>, AccessError> {
        if row_ids.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        queries::database_row_access::get_database_rows_access(&self.pool, row_ids, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip_all, fields(database_count = database_ids.len(), source_id_count = tracing::field::Empty))]
    async fn get_databases_access(
        &self,
        database_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<std::collections::HashMap<Uuid, DomainAccessLevel>, AccessError> {
        if database_ids.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        queries::database_access::get_databases_access(&self.pool, database_ids, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip_all, fields(form_count = form_ids.len(), source_id_count = tracing::field::Empty))]
    async fn get_forms_access(
        &self,
        form_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<std::collections::HashMap<Uuid, DomainAccessLevel>, AccessError> {
        if form_ids.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        queries::form_access::get_forms_access(&self.pool, form_ids, &source_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_scheduled_action_access(
        &self,
        scheduled_action_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let Ok(scheduled_action_uuid) = scheduled_action_id.parse::<Uuid>() else {
            return Ok(None);
        };
        let source_ids = user_source_ids(&self.pool, user_id).await?;
        queries::scheduled_action_access::get_scheduled_action_access(
            &self.pool,
            &scheduled_action_uuid,
            &source_ids,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn accessible_scheduled_action_ids(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<Uuid>, AccessError> {
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        queries::scheduled_action_access::accessible_scheduled_action_ids(&self.pool, &source_ids)
            .await
            .map_err(access_error)
    }

    // A macro user id embeds the user's email, so it stays out of the span; the
    // reminder id is what identifies the lookup anyway.
    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_reminder_access(
        &self,
        reminder_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let reminder_uuid = reminder_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid reminder ID format"))?;
        // An anonymous caller can never own a reminder, so skip the query.
        let Some(user_id) = user_id else {
            return Ok(None);
        };

        let owns = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM reminder WHERE id = $1 AND user_id = $2
               ) AS "owns!""#,
            reminder_uuid,
            user_id.as_ref(),
        )
        .fetch_one(&self.pool)
        .await
        .map_err(access_error)?;

        // Owner or nothing: a reminder has no sharing model to grade.
        Ok(owns.then_some(DomainAccessLevel::Owner))
    }

    #[tracing::instrument(err, skip(self), fields(source_id_count = tracing::field::Empty))]
    async fn get_team_entity_access(
        &self,
        bot_id: BotId,
        team_id: Uuid,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Option<DomainAccessLevel>, AccessError> {
        let entity_uuid = entity_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid entity ID format"))?;
        let bot_principal = bot_id.into_storage_id();
        let source_ids = team_scope_source_ids(&self.pool, &bot_principal, &team_id).await?;

        let access = match entity_type {
            EntityType::Document => {
                queries::document_access::get_document_access(
                    &self.pool,
                    &entity_uuid,
                    &source_ids,
                    None,
                )
                .await
            }
            EntityType::Chat => {
                queries::chat_access::get_chat_access(&self.pool, &entity_uuid, &source_ids).await
            }
            EntityType::Project => {
                queries::project_access::get_project_access(&self.pool, &entity_uuid, &source_ids)
                    .await
            }
            EntityType::EmailThread => {
                queries::thread_access::get_thread_access(
                    &self.pool,
                    &entity_uuid,
                    &source_ids,
                    None,
                )
                .await
            }
            EntityType::Call => {
                queries::call_access::get_call_access(&self.pool, &entity_uuid, &source_ids).await
            }
            EntityType::AgentSession => {
                queries::agent_session_access::get_agent_session_access(
                    &self.pool,
                    &entity_uuid,
                    &source_ids,
                )
                .await
            }
            EntityType::Initiative => {
                queries::initiative_access::get_initiative_access(
                    &self.pool,
                    &entity_uuid,
                    &source_ids,
                )
                .await
            }
            EntityType::CrmPipeline => {
                queries::pipeline_access::get_pipeline_access(&self.pool, entity_uuid, &source_ids).await
            }
            EntityType::Database => {
                queries::database_access::get_database_access(
                    &self.pool,
                    &entity_uuid,
                    &source_ids,
                )
                .await
            }
            EntityType::DatabaseRow => {
                queries::database_row_access::get_database_row_access(
                    &self.pool,
                    &entity_uuid,
                    &source_ids,
                )
                .await
            }
            EntityType::ExternalChat => {
                queries::external_chat_access::get_external_chat_access(&self.pool, &entity_uuid, &source_ids).await
            }
            EntityType::Form => {
                queries::form_access::get_form_access(&self.pool, &entity_uuid, &source_ids).await
            }
            EntityType::User
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::CalendarEvent
            | EntityType::Team
            | EntityType::ForeignEntity
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::Skill
            // Reminders and scheduled actions are user-owned, never reachable
            // through a team scope. A runtime is used by people, not team bots.
            | EntityType::Reminder
            | EntityType::Harness
            | EntityType::ScheduledAction => {
                return Err(AccessError::BadRequest(
                    "Unsupported entity type for team item access",
                ));
            }
        };

        access.map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_team_channel_role(
        &self,
        channel_id: &Uuid,
        team_id: Uuid,
        bot_id: BotId,
    ) -> Result<ChannelRoleResult, AccessError> {
        let bot_principal = bot_id.into_storage_id();
        queries::channel_role::get_team_channel_role(
            &self.pool,
            channel_id,
            &team_id,
            &bot_principal,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn has_team_foreign_entity_access(
        &self,
        foreign_entity_id: &str,
        team_id: Uuid,
        bot_id: BotId,
    ) -> Result<bool, AccessError> {
        let foreign_entity_uuid = foreign_entity_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid foreign entity ID format"))?;
        let bot_principal = bot_id.into_storage_id();
        // Only a membership test: the check below binds the team and the bot.
        let scope_sources =
            queries::get_team_scope_source_ids(&self.pool, &bot_principal, &team_id)
                .await
                .map_err(anyhow_access_error)?;

        if !scope_sources.0.contains(&team_id.to_string())
            || !scope_sources.0.contains(&bot_principal.to_string())
        {
            return Ok(false);
        }

        let (source_ids, source_auth_entities) =
            team_foreign_entity_source_pairs(team_id, bot_principal.as_ref());
        queries::foreign_entity_access::has_foreign_entity_access(
            &self.pool,
            &foreign_entity_uuid,
            &source_ids,
            &source_auth_entities,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_team_crm_company_access(
        &self,
        company_id: &str,
        team_id: Uuid,
    ) -> Result<Option<CrmEntityAccess>, AccessError> {
        let company_uuid = company_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid CRM company ID format"))?;
        queries::crm_company_access::get_team_crm_company_access(
            &self.pool,
            &company_uuid,
            &team_id,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_team_crm_contact_access(
        &self,
        contact_id: &str,
        team_id: Uuid,
    ) -> Result<Option<CrmEntityAccess>, AccessError> {
        let contact_uuid = contact_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid CRM contact ID format"))?;
        queries::crm_contact_access::get_team_crm_contact_access(
            &self.pool,
            &contact_uuid,
            &team_id,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn has_foreign_entity_access(
        &self,
        foreign_entity_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<bool, AccessError> {
        let foreign_entity_uuid = foreign_entity_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid foreign entity ID format"))?;

        let Some(user_id) = user_id else {
            return Ok(false);
        };

        let user_team = queries::team_access::get_user_team(&self.pool, user_id)
            .await
            .map_err(access_error)?;
        let (source_ids, source_auth_entities) = foreign_entity_source_pairs(user_id, user_team);

        queries::foreign_entity_access::has_foreign_entity_access(
            &self.pool,
            &foreign_entity_uuid,
            &source_ids,
            &source_auth_entities,
        )
        .await
        .map_err(access_error)
    }

    async fn get_crm_companies_access(
        &self,
        company_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<HashMap<Uuid, CrmEntityAccess>, AccessError> {
        queries::crm_company_access::get_crm_companies_access(&self.pool, company_ids, user_id)
            .await
            .map_err(access_error)
    }

    async fn get_crm_contacts_access(
        &self,
        contact_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<HashMap<Uuid, CrmEntityAccess>, AccessError> {
        queries::crm_contact_access::get_crm_contacts_access(&self.pool, contact_ids, user_id)
            .await
            .map_err(access_error)
    }

    /// One team lookup and one statement per batch, where
    /// [`Self::has_foreign_entity_access`] makes both per entity.
    #[tracing::instrument(err, skip_all, fields(foreign_entity_count = foreign_entity_ids.len()))]
    async fn foreign_entities_with_access(
        &self,
        foreign_entity_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<std::collections::HashSet<Uuid>, AccessError> {
        if foreign_entity_ids.is_empty() {
            return Ok(std::collections::HashSet::new());
        }
        let user_team = queries::team_access::get_user_team(&self.pool, user_id)
            .await
            .map_err(access_error)?;
        let (source_ids, source_auth_entities) = foreign_entity_source_pairs(user_id, user_team);
        queries::foreign_entity_access::foreign_entities_with_access(
            &self.pool,
            foreign_entity_ids,
            &source_ids,
            &source_auth_entities,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(skip_all, err)]
    async fn visible_crm_entities(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> Result<std::collections::HashSet<(EntityType, String)>, AccessError> {
        queries::crm_batch_access::visible_entities(&self.pool, user.as_ref(), entities)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_crm_company_access(
        &self,
        company_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<CrmEntityAccess>, AccessError> {
        let company_uuid = company_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid CRM company ID format"))?;
        let Some(user_id) = user_id else {
            return Ok(None);
        };
        queries::crm_company_access::get_crm_company_access(&self.pool, &company_uuid, user_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_import_pipeline_access(
        &self,
        pipeline_id: Uuid,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<ImportAccess<Option<DomainAccessLevel>>, AccessError> {
        queries::import_access::import_pipeline_access(&self.pool, pipeline_id, user_id.as_ref())
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_import_crm_company_access(
        &self,
        company_id: Uuid,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<ImportAccess<Option<CrmEntityAccess>>, AccessError> {
        queries::import_access::import_company_access(&self.pool, company_id, user_id.as_ref())
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_import_crm_contact_access(
        &self,
        contact_id: Uuid,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<ImportAccess<Option<CrmEntityAccess>>, AccessError> {
        queries::import_access::import_contact_access(&self.pool, contact_id, user_id.as_ref())
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip_all)]
    async fn get_merged_crm_company_ids(
        &self,
        company_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, Uuid>, AccessError> {
        queries::crm_company_access::get_merged_crm_company_ids(&self.pool, company_ids)
            .await
            .map_err(access_error)
    }

    async fn get_merged_crm_history_ids(
        &self,
        entities: &[(EntityType, String)],
    ) -> Result<entity_access_core::models::MergedCrmIds, AccessError> {
        queries::crm_history::merged_history_ids(&self.pool, entities)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip_all)]
    async fn get_merged_crm_contact_ids(
        &self,
        contact_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, Uuid>, AccessError> {
        queries::crm_contact_access::get_merged_crm_contact_ids(&self.pool, contact_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_crm_contact_access(
        &self,
        contact_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<CrmEntityAccess>, AccessError> {
        let contact_uuid = contact_id
            .parse::<Uuid>()
            .map_err(|_| AccessError::BadRequest("Invalid CRM contact ID format"))?;
        let Some(user_id) = user_id else {
            return Ok(None);
        };
        queries::crm_contact_access::get_crm_contact_access(&self.pool, &contact_uuid, user_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn check_user_channel_membership(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        channel_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, AccessError> {
        queries::channel_membership::check_user_channel_membership(&self.pool, user_id, channel_ids)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_channel_role(
        &self,
        channel_id: &Uuid,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        user_org_id: Option<i64>,
    ) -> Result<ChannelRoleResult, AccessError> {
        queries::channel_role::get_channel_role(
            &self.pool,
            channel_id,
            user_id.map(AsRef::as_ref).unwrap_or(""),
            user_org_id,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, user_id), fields(source_id_count = tracing::field::Empty))]
    async fn get_relationship_access(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<entity_access_core::models::AccessLevel>, AccessError> {
        if !matches!(
            entity_type,
            EntityType::Document | EntityType::EmailThread | EntityType::Call
        ) {
            return Err(AccessError::BadRequest(
                "relationship access covers documents, email threads and calls",
            ));
        }
        let source_ids = user_source_ids(&self.pool, Some(user_id)).await?;
        tracing::Span::current().record("source_id_count", source_ids.0.len());
        let level = match entity_type {
            EntityType::EmailThread => queries::thread_access::get_thread_relationship_access(
                &self.pool,
                entity_id,
                &source_ids,
                user_id,
            )
            .await
            .map_err(access_error)?,
            EntityType::Call => queries::call_access::get_call_relationship_access(
                &self.pool,
                entity_id,
                &source_ids,
            )
            .await
            .map_err(access_error)?,
            _ => queries::document_access::get_document_relationship_access(
                &self.pool,
                entity_id,
                &source_ids,
                user_id,
            )
            .await
            .map_err(access_error)?,
        };
        Ok(level)
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_channel_relationship_role(
        &self,
        channel_id: &Uuid,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<ChannelRoleResult, AccessError> {
        queries::channel_role::get_channel_relationship_role(
            &self.pool,
            channel_id,
            user_id.as_ref(),
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_entity_users(
        &self,
        entity_id: &uuid::Uuid,
        entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        if entity_type == EntityType::CrmPipeline {
            return Ok(queries::entity_audiences::get_entity_audiences(
                &self.pool,
                &[*entity_id],
                entity_type,
            )
            .await
            .map_err(access_error)?
            .into_iter()
            .flat_map(|audience| audience.users)
            .collect());
        }
        if matches!(entity_type, EntityType::CrmCompany | EntityType::CrmContact) {
            return queries::crm_entity_users::get_crm_entity_users(
                &self.pool,
                entity_id,
                entity_type,
            )
            .await
            .map_err(access_error);
        }
        queries::get_entity_users(&self.pool, entity_id, entity_type)
            .await
            .map_err(anyhow_access_error)
    }

    #[tracing::instrument(err, skip(self, entity_ids), fields(entity_count = entity_ids.len()))]
    async fn get_entity_grant_audiences(
        &self,
        entity_ids: &[Uuid],
        entity_type: EntityType,
    ) -> Result<Vec<EntityAudience>, AccessError> {
        queries::entity_audiences::get_entity_audiences(&self.pool, entity_ids, entity_type)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_entity_users_uncached(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        // The CRM listings have no process cache, and a pipeline's team
        // grants reach only members with CRM access, as the cached listing
        // decides.
        if matches!(
            entity_type,
            EntityType::CrmCompany | EntityType::CrmContact | EntityType::CrmPipeline
        ) {
            return self.get_entity_users(entity_id, entity_type).await;
        }
        queries::get_entity_users_uncached(&self.pool, entity_id, entity_type)
            .await
            .map_err(anyhow_access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_direct_entity_users(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        let users = sqlx::query_scalar!(
            "SELECT source_id FROM entity_access WHERE entity_id = $1 AND entity_type = $2 AND source_type = 'user' AND granted_from_project_id IS NULL",
            entity_id,
            entity_type.as_ref(),
        )
        .fetch_all(&self.pool)
        .await.map_err(access_error)?;
        users
            .into_iter()
            .map(|user| {
                MacroUserIdStr::parse_from_str(&user)
                    .map(|user| user.into_owned())
                    .map_err(|error| anyhow_access_error(anyhow::anyhow!(error)))
            })
            .collect()
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_entity_users_at_least(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        min_level: entity_access_core::models::AccessLevel,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        queries::entity_accessor::entity_users_at_least(
            &self.pool,
            entity_id,
            entity_type,
            min_level,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_entity_granted_teams(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        min_level: Option<entity_access_core::models::AccessLevel>,
    ) -> Result<Vec<Uuid>, AccessError> {
        queries::entity_teams::granted_teams(&self.pool, entity_id, entity_type, min_level)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_channel_team(&self, channel_id: &Uuid) -> Result<Option<Uuid>, AccessError> {
        queries::entity_teams::channel_team(&self.pool, channel_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_crm_entity_team(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
    ) -> Result<Option<Uuid>, AccessError> {
        queries::entity_teams::crm_team(&self.pool, entity_id, entity_type)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, users), fields(user_count = users.len()))]
    async fn get_crm_team_viewers(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        team_id: &Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        let users: Vec<String> = users.iter().map(|user| user.as_ref().to_owned()).collect();
        let viewers = queries::entity_teams::crm_team_viewers(
            &self.pool,
            entity_id,
            entity_type,
            team_id,
            &users,
        )
        .await
        .map_err(access_error)?;
        Ok(viewers
            .into_iter()
            .filter_map(|user| {
                MacroUserIdStr::parse_from_str(&user)
                    .ok()
                    .map(|user| user.into_owned())
            })
            .collect())
    }

    #[tracing::instrument(err, skip(self, principal_id))]
    async fn is_entity_user(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        principal_id: &str,
    ) -> Result<bool, AccessError> {
        queries::entity_accessor::is_entity_user(&self.pool, entity_id, entity_type, principal_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, principal_id))]
    async fn is_direct_entity_user(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        principal_id: &str,
    ) -> Result<bool, AccessError> {
        queries::entity_accessor::is_direct_entity_user(
            &self.pool,
            entity_id,
            entity_type,
            principal_id,
        )
        .await
        .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self, principal_id))]
    async fn is_channel_user(
        &self,
        channel_id: &Uuid,
        principal_id: &str,
    ) -> Result<bool, AccessError> {
        queries::entity_accessor::is_channel_user(&self.pool, channel_id, principal_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_channel_users(
        &self,
        channel_id: &Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        queries::channel_users::get_channel_users(&self.pool, channel_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_current_channel_users(
        &self,
        channel_id: &Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        queries::channel_users::read_channel_users(&self.pool, channel_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_call_channel(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        let row = queries::call_channel::get_call_channel(&self.pool, call_id)
            .await
            .map_err(access_error)?;
        Ok(row.map(|r| CallChannelInfo {
            channel_id: r.channel_id,
            share_permission_id: r.share_permission_id,
            imported: r.imported,
        }))
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_database_row_database(&self, row_id: &Uuid) -> Result<Option<Uuid>, AccessError> {
        queries::database_row_access::get_database_row_database(&self.pool, row_id)
            .await
            .map_err(access_error)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_call_channel_by_channel_id(
        &self,
        channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        let row = queries::call_channel::get_call_channel_by_channel_id(&self.pool, channel_id)
            .await
            .map_err(access_error)?;
        Ok(row.map(|r| CallChannelInfo {
            channel_id: r.channel_id,
            share_permission_id: r.share_permission_id,
            imported: r.imported,
        }))
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_user_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        queries::team_access::get_user_team(&self.pool, user_id)
            .await
            .map_err(access_error)
    }
}

/// Classify an anyhow-wrapped query failure by downcasting to the sqlx error
/// when there is one, so genuine database outages surface as `Unavailable`
/// instead of hiding in `Internal`. A source id lookup shared between
/// concurrent callers hands each of them the same error behind an `Arc`.
pub(super) fn anyhow_access_error(e: anyhow::Error) -> AccessError {
    let e = match e.downcast::<sqlx::Error>() {
        Ok(sqlx_error) => return access_error(sqlx_error),
        Err(other) => other,
    };

    match e.downcast::<Arc<sqlx::Error>>() {
        Ok(shared) => {
            let transient = is_transient(&shared);
            classified(transient, rootcause::report!(shared).into_dynamic())
        }
        Err(other) => AccessError::Internal(rootcause::report!(other).into_dynamic()),
    }
}

// The domain error stays sqlx-free; this adapter owns the classification,
// where the error is still concrete: connection-level failures (and Postgres
// serialization/deadlock aborts, which are safe to retry) are `Unavailable`;
// everything else is a bug or bad data, so retrying won't help. The raw sqlx
// error travels inside the report, so nothing is lost from the logs.
//
// A function rather than `From<sqlx::Error> for AccessError`: the orphan rule
// would put that impl in the sqlx-free domain crate.
pub(crate) fn access_error(e: sqlx::Error) -> AccessError {
    let transient = is_transient(&e);
    classified(transient, rootcause::report!(e).into_dynamic())
}

fn is_transient(e: &sqlx::Error) -> bool {
    matches!(
        e,
        sqlx::Error::PoolTimedOut
            | sqlx::Error::PoolClosed
            | sqlx::Error::WorkerCrashed
            | sqlx::Error::Io(_)
            | sqlx::Error::Tls(_)
    ) || matches!(
        e,
        sqlx::Error::Database(db)
            if matches!(db.code().as_deref(), Some("40001") | Some("40P01"))
    )
}

/// How a failed statement of a batched check failed, classified as
/// [`AccessError`] is.
pub(super) fn check_failure(e: &sqlx::Error) -> CheckFailure {
    if is_transient(e) {
        CheckFailure::Unavailable
    } else {
        CheckFailure::Internal
    }
}

fn classified(transient: bool, report: rootcause::Report) -> AccessError {
    if transient {
        AccessError::Unavailable(report)
    } else {
        AccessError::Internal(report)
    }
}
