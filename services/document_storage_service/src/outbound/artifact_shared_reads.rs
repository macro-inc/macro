//! Shared reads' view of databases, people and notifications, through the
//! databases domain, its SQL service, entity access and the notification
//! ingress.

use std::collections::HashSet;
use std::sync::Arc;

use artifacts::domain::error::ArtifactError;
use artifacts::domain::shared_reads::models::{Answer, QueryRun, QueryTarget};
use artifacts::domain::shared_reads::ports::{SharedQueries, SharedReadNotices, SharedReadPeople};
use databases::domain::models::{DatabaseError, DatabaseId, QueryId, SavedQueryError, Viewer};
use databases::domain::ports::{DatabaseMetadataReads, DatabasesService};
use databases::domain::receipt::database_receipt;
use databases_sql::SqlError;
use entity_access::domain::models::{
    AccessError, EntityAccessReceipt, EntityType, OwnerAccessLevel, ViewAccessLevel,
};
use entity_access::domain::ports::EntityAccessService as _;
use macro_user_id::user_id::MacroUserIdStr;
use model_notifications::ArtifactSharedReadWaitingMetadata;
use notification::domain::models::SendNotificationRequestBuilder;
use notification::domain::service::NotificationIngress;
use sqlx::PgPool;
use uuid::Uuid;

use crate::api::context::{
    DatabasesServiceType, DssContactReads, DssSoupService, EntityAccessService,
    NotificationIngressType,
};

/// The SQL service shared reads run saved queries with.
pub(crate) type SharedReadsSql = databases_sql::DatabasesSql<
    DatabasesServiceType,
    EntityAccessService,
    DssSoupService,
    DssContactReads,
>;

fn internal(error: impl std::fmt::Debug) -> ArtifactError {
    ArtifactError::Internal(anyhow::anyhow!("{error:?}"))
}

fn viewer(user: &MacroUserIdStr<'static>) -> Viewer {
    Viewer {
        user_id: user.clone(),
        acting_bot: None,
    }
}

/// Whether an access check refused, rather than failed.
fn refused(error: &AccessError) -> bool {
    matches!(
        error,
        AccessError::Unauthorized
            | AccessError::UnauthorizedWithMessage(_)
            | AccessError::NotFound(_)
    )
}

/// Saved queries and databases as a person can see them.
#[derive(Clone)]
pub(crate) struct DssSharedQueries {
    pub(crate) sql: Arc<SharedReadsSql>,
    pub(crate) databases: Arc<DatabasesServiceType>,
    pub(crate) access: Arc<EntityAccessService>,
}

impl DssSharedQueries {
    async fn view_receipt(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> Result<Option<EntityAccessReceipt<ViewAccessLevel>>, ArtifactError> {
        match database_receipt::<ViewAccessLevel, _>(
            self.access.as_ref(),
            &viewer(user),
            DatabaseId::from_uuid(database_id),
        )
        .await
        {
            Ok(receipt) => Ok(Some(receipt)),
            Err(error) if refused(&error) => Ok(None),
            Err(error) => Err(internal(error)),
        }
    }
}

impl SharedQueries for DssSharedQueries {
    async fn target(
        &self,
        user: &MacroUserIdStr<'static>,
        query_id: Uuid,
    ) -> Result<Option<QueryTarget>, ArtifactError> {
        let saved = match self
            .databases
            .get_query(viewer(user), QueryId::from_uuid(query_id))
            .await
        {
            Ok(saved) => saved,
            Err(SavedQueryError::NotFound) => return Ok(None),
            Err(error) => return Err(internal(error)),
        };
        let Some(database_id) = saved.database_id else {
            return Ok(None);
        };
        let Some(receipt) = self.view_receipt(user, database_id.into_uuid()).await? else {
            return Ok(None);
        };
        match self.databases.get_database(receipt).await {
            Ok(detail) => Ok(Some(QueryTarget {
                database_id: database_id.into_uuid(),
                database_name: detail.database.name,
            })),
            Err(DatabaseError::NotFound | DatabaseError::Unauthorized) => Ok(None),
            Err(error) => Err(internal(error)),
        }
    }

    async fn run(
        &self,
        user: &MacroUserIdStr<'static>,
        query_id: Uuid,
    ) -> Result<QueryRun, ArtifactError> {
        match self
            .sql
            .run_saved_query(viewer(user), QueryId::from_uuid(query_id))
            .await
        {
            Ok(result) => Ok(QueryRun::Answered(Answer {
                row_count: result.row_count as u64,
                result: serde_json::to_value(&result).map_err(internal)?,
            })),
            Err(SqlError::NotFound) => Ok(QueryRun::NoAccess),
            Err(error) => Err(internal(error)),
        }
    }

    async fn owns_database(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> Result<bool, ArtifactError> {
        match database_receipt::<OwnerAccessLevel, _>(
            self.access.as_ref(),
            &viewer(user),
            DatabaseId::from_uuid(database_id),
        )
        .await
        {
            Ok(_) => Ok(true),
            Err(error) if refused(&error) => Ok(false),
            Err(error) => Err(internal(error)),
        }
    }

    async fn can_view_database(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> Result<bool, ArtifactError> {
        Ok(self.view_receipt(user, database_id).await?.is_some())
    }

    async fn database_name(&self, database_id: Uuid) -> Result<Option<String>, ArtifactError> {
        // The Access tab names what a read shares to everyone who can open
        // the artifact, so the name is read without the caller's access.
        let receipt = EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
            &database_id.to_string(),
            EntityType::Database,
        );
        match self.databases.database_metadata(receipt).await {
            Ok(database) => Ok(Some(database.name)),
            Err(DatabaseError::NotFound) => Ok(None),
            Err(error) => Err(internal(error)),
        }
    }
}

/// People's names, teams and audiences.
#[derive(Clone)]
pub(crate) struct DssSharedReadPeople {
    pub(crate) pool: PgPool,
    pub(crate) access: Arc<EntityAccessService>,
}

/// How a reader sees someone with no first or last name.
const UNNAMED_PERSON: &str = "Someone";

impl SharedReadPeople for DssSharedReadPeople {
    async fn name(&self, user: &MacroUserIdStr<'static>) -> Result<String, ArtifactError> {
        let row = sqlx::query!(
            r#"
            SELECT info.first_name, info.last_name
            FROM "User" person
            JOIN macro_user_info info ON info.macro_user_id = person.macro_user_id
            WHERE person.id = $1
            "#,
            user.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        let name = row
            .map(|row| {
                [row.first_name, row.last_name]
                    .into_iter()
                    .flatten()
                    .map(|part| part.trim().to_owned())
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|name| !name.is_empty());
        // Never the user id: it holds their email, and this name reaches
        // everyone who reads the artifact, visitors by link included.
        Ok(name.unwrap_or_else(|| UNNAMED_PERSON.to_owned()))
    }

    async fn team_of(&self, user: &MacroUserIdStr<'static>) -> Result<Option<Uuid>, ArtifactError> {
        Ok(self
            .access
            .get_user_team(user)
            .await
            .map_err(internal)?
            .map(|team| team.team_id))
    }

    async fn artifact_audience(&self, document_id: &str) -> Result<Vec<String>, ArtifactError> {
        Ok(self
            .access
            .get_users_by_entity(document_id, EntityType::Document)
            .await
            .map_err(internal)?
            .into_iter()
            .map(|user| user.as_ref().to_owned())
            .collect())
    }

    async fn database_audience(&self, database_id: Uuid) -> Result<Vec<String>, ArtifactError> {
        Ok(self
            .access
            .get_users_by_entity(&database_id.to_string(), EntityType::Database)
            .await
            .map_err(internal)?
            .into_iter()
            .map(|user| user.as_ref().to_owned())
            .collect())
    }
}

/// How a notice names the owner's own agent, which it can't name as its sender.
const OWNERS_AGENT: &str = "Your agent";

/// The owner's inbox notification that a shared read waits for them.
#[derive(Clone)]
pub(crate) struct DssSharedReadNotices {
    pub(crate) ingress: Arc<NotificationIngressType>,
}

impl SharedReadNotices for DssSharedReadNotices {
    #[tracing::instrument(name = "artifact.shared_read.notify_owner", skip_all, fields(document_id, reads = names.len()))]
    async fn waiting(
        &self,
        owner: &MacroUserIdStr<'static>,
        actor: Option<&MacroUserIdStr<'static>>,
        document_id: &str,
        document_name: &str,
        names: &[String],
    ) {
        let request = SendNotificationRequestBuilder {
            notification_entity: model_entity::EntityType::Document
                .with_entity_string(document_id.to_owned()),
            secondary_notification_entity: None,
            sender_id: actor.cloned(),
            recipient_ids: HashSet::from([owner.clone()]),
            notification: ArtifactSharedReadWaitingMetadata {
                artifact_name: document_name.to_owned(),
                reads: names.to_vec(),
                // No sender means the owner's own agent made the change.
                sender_display_name: actor.is_none().then(|| OWNERS_AGENT.to_owned()),
            },
        }
        .into_request()
        .with_apns()
        .with_conn_gateway();
        if let Err(error) = self.ingress.send_notification(request).await {
            tracing::warn!(error = ?error, "could not tell an artifact's owner a shared read waits");
        }
    }
}
