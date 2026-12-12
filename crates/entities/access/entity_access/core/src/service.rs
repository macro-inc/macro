//! Entity access service implementation.

use std::{
    collections::{HashMap, HashSet},
    marker::PhantomData,
    str::FromStr,
    sync::Arc,
};

use crate::{
    models::{
        AccessError, AccessLevel, AgentSessionParent, BotAccessScope, BotId, CallChannelInfo,
        CallListReach, ChannelRoleResult, CheckFailure, CrmEntityAccess, CrmPermissionWithTeam,
        Entity, EntityAccessAuth, EntityAccessReceipt, EntityAudience, EntityPermission,
        EntityType, ImportAccess, RequiredPermission, TeamRole, UserTeamInfo, ViewAccessLevel,
    },
    ports::{
        AccessRepository, AccessibleDatabases, AccessibleForms, AccessiblePipelines,
        EntityAccessService, EntityAudienceLookup, EntityTeamAccess, ScheduledActionGrants,
    },
};
use futures::{StreamExt, stream};
use macro_user_id::{
    cowlike::CowLike, lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr,
};
use tracing::Level;
use uuid::Uuid;

/// Entities a batch looks up one at a time at once, as the GraphQL permission
/// loader did before batches settled documents and owned threads.
const MAX_CONCURRENT_PERMISSION_LOOKUPS: usize = 16;

/// Implementation of the [`EntityAccessService`].
///
/// This service orchestrates access checks by:
/// 1. Delegating to [`AccessRepository`] for database queries
/// 2. Applying business rules (owner always has access, etc.)
#[derive(Clone)]
pub struct EntityAccessServiceImpl<R> {
    repo: R,
    /// Document access levels already read, in a service that answers for one
    /// read-only request ([`Self::for_one_query`]).
    read_documents: Option<Arc<ReadDocumentLevels>>,
}

/// Each document's access level for a user, as one request read it; `None`
/// is no access. The lock is held across the read that fills it, so a second
/// batch over the same documents waits for the first and reads only what the
/// first left out.
#[derive(Default)]
struct ReadDocumentLevels(tokio::sync::Mutex<HashMap<(String, String), Option<AccessLevel>>>);

impl<R> EntityAccessServiceImpl<R>
where
    R: AccessRepository,
{
    /// Create a new entity access service.
    pub fn new(repo: R) -> Self {
        Self {
            repo,
            read_documents: None,
        }
    }

    /// This service for one request that only reads, such as a streamed sync
    /// page: a document's access is read once however many of the request's
    /// loaders ask for it (its permission and its properties), since nothing
    /// the request reads changes under it. Never keep it past that request,
    /// or it would miss sharing changes.
    pub fn for_one_query(&self) -> Self {
        Self {
            repo: self.repo.clone(),
            read_documents: Some(Arc::default()),
        }
    }

    /// The repository's [`AccessRepository::get_documents_access`], each
    /// document read at most once in a service [`Self::for_one_query`].
    async fn documents_access(
        &self,
        document_ids: &[String],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<HashMap<String, AccessLevel>, AccessError> {
        let Some(read_documents) = &self.read_documents else {
            return self.repo.get_documents_access(document_ids, user_id).await;
        };
        let user = user_id.as_ref().to_owned();
        let key = |document_id: &String| (user.clone(), document_id.clone());
        let mut levels = read_documents.0.lock().await;

        // Read only the documents no earlier batch of the request read; a
        // failed read records nothing, so the next batch tries again.
        let unread = document_ids
            .iter()
            .filter(|document_id| !levels.contains_key(&key(document_id)))
            .cloned()
            .collect::<Vec<_>>();
        if !unread.is_empty() {
            let found = self.repo.get_documents_access(&unread, user_id).await?;
            for document_id in unread {
                let level = found.get(&document_id).copied();
                levels.insert(key(&document_id), level);
            }
        }

        Ok(document_ids
            .iter()
            .filter_map(|document_id| {
                let level = levels.get(&key(document_id)).copied().flatten()?;
                Some((document_id.clone(), level))
            })
            .collect())
    }

    /// Get access level for entity types with dedicated repository queries.
    async fn get_optimized_access(
        &self,
        entity_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        match entity_type {
            EntityType::Document => self.repo.get_document_access(entity_id, user_id).await,
            EntityType::Chat => self.repo.get_chat_access(entity_id, user_id).await,
            EntityType::Project => self.repo.get_project_access(entity_id, user_id).await,
            EntityType::EmailThread => self.repo.get_thread_access(entity_id, user_id).await,
            EntityType::Call => self.repo.get_call_access(entity_id, user_id).await,
            EntityType::AgentSession => {
                let direct = self
                    .repo
                    .get_agent_session_access(entity_id, user_id)
                    .await?;
                let parent_access = match self.repo.get_agent_session_parent(entity_id).await? {
                    Some(AgentSessionParent::Document(document)) => {
                        self.repo.get_document_access(&document, user_id).await?
                    }
                    // Call history and chat require sign-in, including public
                    // call links. Their sessions inherit the same boundary.
                    Some(AgentSessionParent::Call(call_id)) if user_id.is_some() => {
                        self.repo
                            .get_call_access(&call_id.to_string(), user_id)
                            .await?
                    }
                    Some(AgentSessionParent::Call(_)) | None => None,
                };
                Ok(direct.max(parent_access.map(session_permission_from_parent)))
            }
            EntityType::Initiative => self.repo.get_initiative_access(entity_id, user_id).await,
            EntityType::CrmPipeline => self.repo.get_pipeline_access(entity_id, user_id).await,
            EntityType::Database => self.repo.get_database_access(entity_id, user_id).await,
            EntityType::DatabaseRow => self.repo.get_database_row_access(entity_id, user_id).await,
            EntityType::Form => self.repo.get_form_access(entity_id, user_id).await,
            EntityType::ExternalChat => {
                self.repo.get_external_chat_access(entity_id, user_id).await
            }
            EntityType::Harness => self.repo.get_harness_access(entity_id, user_id).await,
            EntityType::ScheduledAction => {
                self.repo
                    .get_scheduled_action_access(entity_id, user_id)
                    .await
            }
            EntityType::CalendarEvent => {
                self.repo
                    .get_calendar_event_access(entity_id, user_id)
                    .await
            }
            _ => unreachable!("Only optimized types should call this method"),
        }
    }

    /// What a lookup for the whole batch settles for each of `entities`: every
    /// document, CRM company, CRM contact and foreign entity, the email
    /// threads the user owns, and the databases and forms a grant reaches.
    /// `None` leaves the entity to its own lookup, as does a batch lookup that
    /// fails.
    async fn batch_settled_permissions(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entities: &[entity_kind::Entity<'_>],
    ) -> Vec<Option<Result<EntityPermission, AccessError>>> {
        let document_ids = entities
            .iter()
            .filter(|entity| entity.entity_type == EntityType::Document)
            .map(|entity| entity.entity_id.to_string())
            .collect::<Vec<_>>();
        let thread_ids = entities
            .iter()
            .filter(|entity| entity.entity_type == EntityType::EmailThread)
            .filter_map(|entity| Uuid::parse_str(&entity.entity_id).ok())
            .collect::<Vec<_>>();

        let uuids_of = |entity_type: EntityType| {
            entities
                .iter()
                .filter(|entity| entity.entity_type == entity_type)
                .filter_map(|entity| Uuid::parse_str(&entity.entity_id).ok())
                .collect::<Vec<_>>()
        };
        let database_ids = uuids_of(EntityType::Database);
        let form_ids = uuids_of(EntityType::Form);
        let company_ids = uuids_of(EntityType::CrmCompany);
        let contact_ids = uuids_of(EntityType::CrmContact);
        let foreign_entity_ids = uuids_of(EntityType::ForeignEntity);

        // A batch read that fails settles nothing: each of its entities takes
        // its own lookup instead.
        let (
            document_levels,
            owned_threads,
            database_levels,
            form_levels,
            company_access,
            contact_access,
            foreign_access,
        ) = futures::join!(
            async {
                if document_ids.is_empty() {
                    return None;
                }
                self.documents_access(&document_ids, user_id)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(?error, "bulk document access check failed");
                    })
                    .ok()
            },
            async {
                if thread_ids.is_empty() {
                    return None;
                }
                self.repo
                    .get_owned_email_thread_ids(&thread_ids, user_id)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(?error, "bulk email thread ownership check failed");
                    })
                    .ok()
                    .map(|owned| owned.into_iter().collect::<HashSet<_>>())
            },
            async {
                if database_ids.is_empty() {
                    return None;
                }
                self.repo
                    .get_databases_access(&database_ids, user_id)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(?error, "bulk database access check failed");
                    })
                    .ok()
            },
            async {
                if form_ids.is_empty() {
                    return None;
                }
                self.repo
                    .get_forms_access(&form_ids, user_id)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(?error, "bulk form access check failed");
                    })
                    .ok()
            },
            async {
                if company_ids.is_empty() {
                    return None;
                }
                self.repo
                    .get_crm_companies_access(&company_ids, user_id)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(?error, "bulk CRM company access check failed");
                    })
                    .ok()
            },
            async {
                if contact_ids.is_empty() {
                    return None;
                }
                self.repo
                    .get_crm_contacts_access(&contact_ids, user_id)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(?error, "bulk CRM contact access check failed");
                    })
                    .ok()
            },
            async {
                if foreign_entity_ids.is_empty() {
                    return None;
                }
                self.repo
                    .foreign_entities_with_access(&foreign_entity_ids, user_id)
                    .await
                    .inspect_err(|error| {
                        tracing::warn!(?error, "bulk foreign entity access check failed");
                    })
                    .ok()
            },
        );
        // A database or form the batch found no grant on may still answer to
        // its own lookup (a public form), so only a grant settles one.
        let granted = |levels: &Option<HashMap<Uuid, AccessLevel>>, id: &str| {
            let level = *levels.as_ref()?.get(&Uuid::parse_str(id).ok()?)?;
            Some(Ok(EntityPermission::AccessLevel {
                access_level: level,
            }))
        };

        // A CRM record or foreign entity the batch found no access to is
        // refused, as its own lookup would refuse it.
        let crm = |access: &Option<HashMap<Uuid, CrmEntityAccess>>, id: &str| {
            let access = access.as_ref()?;
            let id = Uuid::parse_str(id).ok()?;
            Some(
                access
                    .get(&id)
                    .map(|access| EntityPermission::AccessLevel {
                        access_level: access.access_level,
                    })
                    .ok_or(AccessError::Unauthorized),
            )
        };

        entities
            .iter()
            .map(|entity| match entity.entity_type {
                EntityType::CrmCompany => crm(&company_access, &entity.entity_id),
                EntityType::CrmContact => crm(&contact_access, &entity.entity_id),
                EntityType::ForeignEntity => {
                    let granted = foreign_access.as_ref()?;
                    let id = Uuid::parse_str(&entity.entity_id).ok()?;
                    Some(if granted.contains(&id) {
                        Ok(EntityPermission::AccessLevel {
                            access_level: AccessLevel::View,
                        })
                    } else {
                        Err(AccessError::Unauthorized)
                    })
                }
                EntityType::Document => document_levels.as_ref().map(|levels| {
                    levels
                        .get(entity.entity_id.as_ref())
                        .map(|access_level| EntityPermission::AccessLevel {
                            access_level: *access_level,
                        })
                        .ok_or(AccessError::Unauthorized)
                }),
                EntityType::EmailThread => {
                    let owned = owned_threads.as_ref()?;
                    let id = Uuid::parse_str(&entity.entity_id).ok()?;
                    owned
                        .contains(&id)
                        .then_some(Ok(EntityPermission::AccessLevel {
                            access_level: AccessLevel::Owner,
                        }))
                }
                EntityType::Database => granted(&database_levels, &entity.entity_id),
                EntityType::Form => granted(&form_levels, &entity.entity_id),
                _ => None,
            })
            .collect()
    }

    /// Get access level for a channel.
    ///
    /// Channel access is binary - members get View access, non-members get None.
    async fn get_channel_access(
        &self,
        channel_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<AccessLevel>, AccessError> {
        let channel_uuid = Uuid::from_str(channel_id)
            .map_err(|_| AccessError::BadRequest("Invalid channel ID format"))?;

        let user_channels = self
            .repo
            .check_user_channel_membership(user_id, &[channel_uuid])
            .await?;

        if user_channels.contains(&channel_uuid) {
            Ok(Some(AccessLevel::View))
        } else {
            Ok(None)
        }
    }

    /// Get access level for a foreign entity.
    ///
    /// Foreign entity access is binary and always maps to View access.
    async fn get_foreign_entity_access(
        &self,
        entity_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<AccessLevel>, AccessError> {
        let has_access = self
            .repo
            .has_foreign_entity_access(entity_id, user_id)
            .await?;

        if has_access {
            Ok(Some(AccessLevel::View))
        } else {
            Ok(None)
        }
    }

    /// Get access level + owning team for a CRM company via the user's team
    /// membership.
    async fn get_crm_company_access(
        &self,
        entity_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<CrmEntityAccess>, AccessError> {
        self.repo.get_crm_company_access(entity_id, user_id).await
    }

    /// Get access level + owning team for a CRM contact via its parent
    /// company's team.
    async fn get_crm_contact_access(
        &self,
        entity_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> Result<Option<CrmEntityAccess>, AccessError> {
        self.repo.get_crm_contact_access(entity_id, user_id).await
    }

    /// Resolve a call id string to the channel id that owns it.
    ///
    /// Looks up both the active `calls` table and the archived `call_records`
    /// table. Returns `NotFound` if neither has a matching row, or
    /// `BadRequest` if the id is not a valid UUID.
    /// The audience behind `get_users_by_entity` and its uncached variant.
    async fn users_by_entity(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        freshness: Freshness,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        match entity_type {
            // Agent sessions grant their owner directly and their originating
            // channel as a channel source, both of which the generic accessor
            // query expands.
            // A database's audience is exactly its `entity_access` rows, so it
            // resolves the same way a document's does. So is a form's: a public
            // audience is anyone with the link, which no list can name.
            EntityType::ForeignEntity
            | EntityType::Document
            | EntityType::Chat
            | EntityType::Project
            | EntityType::EmailThread
            | EntityType::AgentSession
            | EntityType::Initiative
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::CrmPipeline
            | EntityType::Database
            | EntityType::ExternalChat
            | EntityType::Form => {
                let entity_id = Uuid::parse_str(entity_id).map_err(|_| {
                    AccessError::BadRequest("invalid entity_id for get_users_by_entity")
                })?;

                self.entity_users(&entity_id, entity_type, freshness).await
            }
            // A row's audience is its database's: rows carry no grants.
            EntityType::DatabaseRow => {
                let row_id = Uuid::parse_str(entity_id).map_err(|_| {
                    AccessError::BadRequest("invalid row_id for get_users_by_entity")
                })?;
                match self.repo.get_database_row_database(&row_id).await? {
                    Some(database_id) => {
                        self.entity_users(&database_id, EntityType::Database, freshness)
                            .await
                    }
                    None => Ok(Vec::new()),
                }
            }
            EntityType::Channel => {
                let channel_id = Uuid::parse_str(entity_id).map_err(|_| {
                    AccessError::BadRequest("invalid channel_id for get_users_by_entity")
                })?;
                self.channel_users(&channel_id, freshness).await
            }
            EntityType::Call => match self.resolve_call_channel_id(entity_id).await? {
                Some(channel_id) => self.channel_users(&channel_id, freshness).await,
                None => {
                    let call_id = Uuid::parse_str(entity_id).map_err(|_| {
                        AccessError::BadRequest("invalid call_id for get_users_by_entity")
                    })?;
                    self.repo
                        .get_direct_entity_users(&call_id, EntityType::Call)
                        .await
                }
            },
            _ => Err(AccessError::BadRequest(
                "get_users_by_entity does not support this entity type",
            )),
        }
    }

    async fn entity_users(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        freshness: Freshness,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        match freshness {
            Freshness::Cached => self.repo.get_entity_users(entity_id, entity_type).await,
            Freshness::Uncached => {
                self.repo
                    .get_entity_users_uncached(entity_id, entity_type)
                    .await
            }
        }
    }

    async fn channel_users(
        &self,
        channel_id: &Uuid,
        freshness: Freshness,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        match freshness {
            Freshness::Cached => self.repo.get_channel_users(channel_id).await,
            Freshness::Uncached => self.repo.get_current_channel_users(channel_id).await,
        }
    }

    async fn resolve_call_channel_id(&self, call_id: &str) -> Result<Option<Uuid>, AccessError> {
        let call_uuid = Uuid::from_str(call_id)
            .map_err(|_| AccessError::BadRequest("Invalid call ID format"))?;
        let info = self
            .repo
            .get_call_channel(&call_uuid)
            .await?
            .ok_or(AccessError::NotFound("Call not found"))?;
        Ok(info.channel_id)
    }

    async fn get_user_scope_permission(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityPermission, AccessError> {
        if entity_type != EntityType::Team {
            return self
                .get_entity_permission(Some(user_id), entity_id, entity_type, user_org_id)
                .await;
        }
        self.get_team_permission(user_id, entity_id).await
    }

    async fn get_team_permission(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entity_id: &str,
    ) -> Result<EntityPermission, AccessError> {
        let requested_team_id = Uuid::parse_str(entity_id)
            .map_err(|_| AccessError::BadRequest("Invalid team ID format"))?;
        let user_team = self
            .repo
            .get_user_team(user_id)
            .await?
            .filter(|team| team.team_id == requested_team_id)
            .ok_or(AccessError::Unauthorized)?;

        Ok(EntityPermission::TeamRole {
            role: user_team.role,
        })
    }

    async fn get_team_scope_permission(
        &self,
        bot_id: BotId,
        team_id: Uuid,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityPermission, AccessError> {
        match entity_type {
            EntityType::Document
            | EntityType::Chat
            | EntityType::Project
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::Initiative
            | EntityType::CrmPipeline
            | EntityType::Database
            | EntityType::DatabaseRow
            | EntityType::ExternalChat
            | EntityType::Form => {
                let access_level = self
                    .repo
                    .get_team_entity_access(bot_id, team_id, entity_id, entity_type)
                    .await?
                    .ok_or(AccessError::Unauthorized)?;
                Ok(EntityPermission::AccessLevel { access_level })
            }
            EntityType::AgentSession => {
                let direct = self.repo.get_team_entity_access(bot_id, team_id, entity_id, entity_type).await?;
                let inherited = if let Some(parent) = self.repo.get_agent_session_parent(entity_id).await? {
                    let parent: Entity = parent.into();
                    self.repo.get_team_entity_access(bot_id, team_id, &parent.entity_id, parent.entity_type).await?.map(session_permission_from_parent)
                } else { None };
                Ok(EntityPermission::AccessLevel { access_level: direct.max(inherited).ok_or(AccessError::Unauthorized)? })
            }
            EntityType::Channel => {
                let channel_id = Uuid::parse_str(entity_id)
                    .map_err(|_| AccessError::BadRequest("Invalid channel ID format"))?;
                let role = self
                    .repo
                    .get_team_channel_role(&channel_id, team_id, bot_id)
                    .await?;
                channel_role_result_to_permission(role)
            }
            EntityType::ForeignEntity => {
                let has_access = self
                    .repo
                    .has_team_foreign_entity_access(entity_id, team_id, bot_id)
                    .await?;
                if has_access {
                    Ok(EntityPermission::AccessLevel {
                        access_level: AccessLevel::View,
                    })
                } else {
                    Err(AccessError::Unauthorized)
                }
            }
            EntityType::CrmCompany => {
                self.repo
                    .get_team_crm_company_access(entity_id, team_id)
                    .await?
                    .ok_or(AccessError::Unauthorized)?;
                Ok(EntityPermission::AccessLevel {
                    access_level: AccessLevel::View,
                })
            }
            EntityType::CrmContact => {
                self.repo
                    .get_team_crm_contact_access(entity_id, team_id)
                    .await?
                    .ok_or(AccessError::Unauthorized)?;
                Ok(EntityPermission::AccessLevel {
                    access_level: AccessLevel::View,
                })
            }
            EntityType::Team => {
                let requested_team_id = Uuid::parse_str(entity_id)
                    .map_err(|_| AccessError::BadRequest("Invalid team ID format"))?;
                if requested_team_id != team_id {
                    return Err(AccessError::Unauthorized);
                }
                Ok(EntityPermission::TeamRole {
                    role: TeamRole::Member,
                })
            }
            EntityType::User
            | EntityType::ChannelMessage
            | EntityType::StaticFile
            | EntityType::CalendarEvent
            // A reminder belongs to a user, so a team-scoped bot never reaches one.
            | EntityType::Reminder
            | EntityType::Skill
            // A runtime is used by people; a bot reaches one by being bound to it.
            | EntityType::Harness
            | EntityType::ScheduledAction => {
                Err(AccessError::BadRequest("Unsupported bot entity type"))
            }
        }
    }
}

impl<R> AccessibleDatabases for EntityAccessServiceImpl<R>
where
    R: AccessRepository,
{
    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn accessible_databases(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<(Uuid, AccessLevel)>, AccessError> {
        self.repo.list_database_access(user_id).await
    }
}

impl<R> AccessibleForms for EntityAccessServiceImpl<R>
where
    R: AccessRepository,
{
    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn accessible_forms(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<(Uuid, AccessLevel)>, AccessError> {
        self.repo.list_form_access(user_id).await
    }
}

impl<R> EntityAccessService for EntityAccessServiceImpl<R>
where
    R: AccessRepository,
{
    async fn visible_crm_entities(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> Result<std::collections::HashSet<(EntityType, String)>, AccessError> {
        self.repo.visible_crm_entities(user, entities).await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let entity_permission = self
            .get_entity_permission(Some(user_id), entity_id, entity_type, user_org_id)
            .await?;

        if !entity_permission.satisfies::<T>() {
            return Err(AccessError::Unauthorized);
        }

        Ok(EntityAccessReceipt {
            auth: EntityAccessAuth::Authenticated(MacroUserIdStr(user_id.clone().into_owned())),
            entity: Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            entity_permission,
            _marker: PhantomData,
        })
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn generate_relationship_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entity_id: &Uuid,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let entity_permission = match entity_type {
            EntityType::Channel => channel_role_result_to_permission(
                self.repo
                    .get_channel_relationship_role(entity_id, user_id)
                    .await?,
            )?,
            EntityType::Document | EntityType::EmailThread | EntityType::Call => {
                let access_level = self
                    .repo
                    .get_relationship_access(entity_id, entity_type, user_id)
                    .await?
                    .ok_or(AccessError::Unauthorized)?;
                EntityPermission::AccessLevel { access_level }
            }
            _ => return Err(AccessError::BadRequest("Unsupported entity type")),
        };

        if !entity_permission.satisfies::<T>() {
            return Err(AccessError::Unauthorized);
        }

        Ok(EntityAccessReceipt {
            auth: EntityAccessAuth::Authenticated(MacroUserIdStr(user_id.clone().into_owned())),
            entity: Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            entity_permission,
            _marker: PhantomData,
        })
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip_all, fields(document_count = document_ids.len()))]
    async fn generate_document_view_access_receipts(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        document_ids: &[String],
    ) -> Result<HashMap<String, EntityAccessReceipt<ViewAccessLevel>>, AccessError> {
        let levels = self.documents_access(document_ids, user_id).await?;
        let mut receipts = HashMap::with_capacity(levels.len());
        for (document_id, access_level) in levels {
            // The permission check the single-document path makes: a level
            // below View is a refusal, so the document is left out.
            if let Ok(receipt) = EntityAccessReceipt::try_new_authenticated_user(
                MacroUserIdStr(user_id.clone().into_owned()),
                Entity {
                    entity_id: document_id.clone(),
                    entity_type: EntityType::Document,
                },
                EntityPermission::AccessLevel { access_level },
            ) {
                receipts.insert(document_id, receipt);
            }
        }
        Ok(receipts)
    }

    /// Three lookups for the whole batch (companies, contacts, foreign
    /// entities) where the single-entity path makes one or two per entity.
    #[tracing::instrument(err(level = Level::DEBUG), skip_all, fields(entity_count = entities.len()))]
    async fn generate_record_view_access_receipts(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> Result<HashMap<(EntityType, String), EntityAccessReceipt<ViewAccessLevel>>, AccessError>
    {
        // Malformed ids are left out, as the single path refuses them.
        let ids_of = |kind: EntityType| {
            entities
                .iter()
                .filter(|(entity_type, _)| *entity_type == kind)
                .filter_map(|(_, id)| Uuid::parse_str(id).ok().map(|uuid| (id, uuid)))
                .collect::<Vec<_>>()
        };
        let companies = ids_of(EntityType::CrmCompany);
        let contacts = ids_of(EntityType::CrmContact);
        let foreign_entities = ids_of(EntityType::ForeignEntity);
        let uuids = |ids: &[(&String, Uuid)]| ids.iter().map(|(_, uuid)| *uuid).collect::<Vec<_>>();

        let company_access = if companies.is_empty() {
            HashMap::new()
        } else {
            self.repo
                .get_crm_companies_access(&uuids(&companies), user_id)
                .await?
        };
        let contact_access = if contacts.is_empty() {
            HashMap::new()
        } else {
            self.repo
                .get_crm_contacts_access(&uuids(&contacts), user_id)
                .await?
        };
        let foreign_access = if foreign_entities.is_empty() {
            HashSet::new()
        } else {
            self.repo
                .foreign_entities_with_access(&uuids(&foreign_entities), user_id)
                .await?
        };

        let levels = companies
            .iter()
            .filter_map(|(id, uuid)| {
                company_access
                    .get(uuid)
                    .map(|access| (EntityType::CrmCompany, *id, access.access_level))
            })
            .chain(contacts.iter().filter_map(|(id, uuid)| {
                contact_access
                    .get(uuid)
                    .map(|access| (EntityType::CrmContact, *id, access.access_level))
            }))
            .chain(
                foreign_entities
                    .iter()
                    .filter(|(_, uuid)| foreign_access.contains(uuid))
                    .map(|(id, _)| (EntityType::ForeignEntity, *id, AccessLevel::View)),
            );
        let mut receipts = HashMap::with_capacity(entities.len());
        for (entity_type, entity_id, access_level) in levels {
            // The permission check the single-entity path makes.
            if let Ok(receipt) = EntityAccessReceipt::try_new_authenticated_user(
                MacroUserIdStr(user_id.clone().into_owned()),
                Entity {
                    entity_id: entity_id.clone(),
                    entity_type,
                },
                EntityPermission::AccessLevel { access_level },
            ) {
                receipts.insert((entity_type, entity_id.clone()), receipt);
            }
        }
        Ok(receipts)
    }

    #[tracing::instrument(skip_all, fields(row_count = row_ids.len()))]
    async fn generate_database_row_view_access_receipts(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        row_ids: &[String],
    ) -> HashMap<String, Result<EntityAccessReceipt<ViewAccessLevel>, AccessError>> {
        let mut receipts = HashMap::with_capacity(row_ids.len());
        let mut valid_ids = Vec::with_capacity(row_ids.len());
        for row_id in row_ids {
            match Uuid::parse_str(row_id) {
                Ok(id) => valid_ids.push((row_id, id)),
                Err(_) => {
                    receipts.insert(
                        row_id.clone(),
                        Err(AccessError::BadRequest("Invalid database row ID format")),
                    );
                }
            }
        }
        if valid_ids.is_empty() {
            return receipts;
        }
        let levels = match self
            .repo
            .get_database_rows_access(
                &valid_ids.iter().map(|(_, id)| *id).collect::<Vec<_>>(),
                user_id,
            )
            .await
        {
            Ok(levels) => levels,
            Err(error) => {
                tracing::error!(?error, "bulk database row access check failed");
                for (row_id, _) in valid_ids {
                    receipts.insert(
                        row_id.clone(),
                        Err(AccessError::internal(
                            "bulk database row access check failed",
                        )),
                    );
                }
                return receipts;
            }
        };
        for (row_id, id) in valid_ids {
            let receipt = levels
                .get(&id)
                .ok_or(AccessError::Unauthorized)
                .and_then(|level| {
                    EntityAccessReceipt::try_new_authenticated_user(
                        MacroUserIdStr(user_id.clone().into_owned()),
                        Entity {
                            entity_id: row_id.clone(),
                            entity_type: EntityType::DatabaseRow,
                        },
                        EntityPermission::AccessLevel {
                            access_level: *level,
                        },
                    )
                });
            receipts.insert(row_id.clone(), receipt);
        }
        receipts
    }

    async fn generate_email_thread_view_access_receipts(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        thread_ids: &[String],
    ) -> HashMap<String, Result<EntityAccessReceipt<ViewAccessLevel>, AccessError>> {
        let mut receipts = HashMap::with_capacity(thread_ids.len());
        let mut valid_ids = Vec::with_capacity(thread_ids.len());

        for thread_id in thread_ids {
            match Uuid::parse_str(thread_id) {
                Ok(id) => valid_ids.push((thread_id.clone(), id)),
                Err(_) => {
                    receipts.insert(
                        thread_id.clone(),
                        Err(AccessError::BadRequest("Invalid thread ID format")),
                    );
                }
            }
        }

        let ids = valid_ids.iter().map(|(_, id)| *id).collect::<Vec<_>>();
        let access = match self.repo.get_threads_access(&ids, user_id).await {
            Ok(access) => access,
            Err(error) => {
                tracing::error!(
                    failed_count = valid_ids.len(),
                    ?error,
                    "bulk email thread access check failed"
                );
                // An outage stays retryable for every thread, as it is for one.
                let failure = match error {
                    AccessError::Unavailable(_) => CheckFailure::Unavailable,
                    _ => CheckFailure::Internal,
                };
                for (thread_id, _) in valid_ids {
                    receipts.insert(
                        thread_id,
                        Err(failure.into_error("bulk email thread access check failed")),
                    );
                }
                return receipts;
            }
        };
        if !access.failed.is_empty() {
            tracing::error!(
                failed_count = access.failed.len(),
                "email thread access check failed for part of the batch"
            );
        }

        // The permission check the single-thread path makes: no level, or one
        // below View, is a refusal. A thread whose check failed is refused too.
        for (thread_id, id) in valid_ids {
            if let Some(failure) = access.failed.get(&id) {
                receipts.insert(
                    thread_id,
                    Err(failure.into_error("email thread access check failed")),
                );
                continue;
            }
            let receipt = access
                .levels
                .get(&id)
                .ok_or(AccessError::Unauthorized)
                .and_then(|level| {
                    EntityAccessReceipt::try_new_authenticated_user(
                        MacroUserIdStr(user_id.clone().into_owned()),
                        Entity {
                            entity_id: thread_id.clone(),
                            entity_type: EntityType::EmailThread,
                        },
                        EntityPermission::AccessLevel {
                            access_level: *level,
                        },
                    )
                });
            receipts.insert(thread_id, receipt);
        }
        receipts
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, scope))]
    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        bot_id: BotId,
        scope: BotAccessScope,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        let entity_permission = match &scope {
            BotAccessScope::User {
                user_id,
                user_org_id,
            } => {
                self.get_user_scope_permission(user_id, *user_org_id, entity_id, entity_type)
                    .await?
            }
            BotAccessScope::Team { team_id } => {
                self.get_team_scope_permission(bot_id, *team_id, entity_id, entity_type)
                    .await?
            }
        };

        EntityAccessReceipt::try_new_bot(
            bot_id.into_storage_id(),
            (&scope).into(),
            Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            entity_permission,
        )
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        match entity_type {
            EntityType::Document
            | EntityType::Chat
            | EntityType::Project
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::CalendarEvent
            | EntityType::AgentSession
            | EntityType::Initiative
            | EntityType::CrmPipeline
            | EntityType::Database
            | EntityType::DatabaseRow
            | EntityType::ExternalChat
            | EntityType::Form
            | EntityType::Harness
            | EntityType::ScheduledAction => {
                self.get_optimized_access(entity_id, user_id, entity_type)
                    .await
            }
            EntityType::Channel => self.get_channel_access(entity_id, user_id).await,
            EntityType::Reminder => self.repo.get_reminder_access(entity_id, user_id).await,
            EntityType::ForeignEntity => self.get_foreign_entity_access(entity_id, user_id).await,
            EntityType::CrmCompany => Ok(self
                .get_crm_company_access(entity_id, user_id)
                .await?
                .map(|a| a.access_level)),
            EntityType::CrmContact => Ok(self
                .get_crm_contact_access(entity_id, user_id)
                .await?
                .map(|a| a.access_level)),
            // Static files are always viewable. This is wrong for owners
            EntityType::StaticFile => Ok(Some(AccessLevel::View)),
            // These entity types either don't have access checks implemented yet, or they should not have access checks.
            // Skill refs are access-checked against the underlying skill document.
            EntityType::Team
            | EntityType::User
            | EntityType::ChannelMessage
            | EntityType::Skill => Ok(None),
        }
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn check_access(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
        required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        let access_level = self
            .get_access_level(user_id, entity_id, entity_type)
            .await?;

        match access_level {
            Some(level) if level >= required_level => Ok(level),
            Some(_) => Err(AccessError::Unauthorized),
            None => Err(AccessError::Unauthorized),
        }
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn check_public_access(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        let access_level = self.get_access_level(None, entity_id, entity_type).await?;

        match access_level {
            Some(level) if level >= required_level => Ok(level),
            Some(_) | None => Err(AccessError::Unauthorized),
        }
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn get_entity_permission(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
        user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        match entity_type {
            EntityType::Team => {
                let user_id = user_id.ok_or(AccessError::Unauthorized)?;
                self.get_team_permission(user_id, entity_id).await
            }
            // Sessions answer a refusal more precisely than the rest, and say
            // so in the log. A session is read the moment its id exists on a
            // client - which is before its create has landed - so "no grant"
            // here is as often a race as a refusal, and the two have to be
            // told apart by whoever is looking: the caller, from the status,
            // and us, from this event. Existence is only asked on the way to
            // refusing, so the extra round trip never touches a granted read.
            EntityType::AgentSession => {
                let access = self
                    .get_optimized_access(entity_id, user_id, entity_type)
                    .await?;
                let Some(access_level) = access else {
                    let exists = self.repo.agent_session_exists(entity_id).await?;
                    tracing::warn!(
                        entity_id,
                        entity_type = "agent_session",
                        signed_in = user_id.is_some(),
                        session_exists = exists,
                        "agent session access denied"
                    );
                    return Err(if exists {
                        AccessError::Unauthorized
                    } else {
                        AccessError::NotFound("agent session")
                    });
                };
                Ok(EntityPermission::AccessLevel { access_level })
            }
            EntityType::Document
            | EntityType::Chat
            | EntityType::Project
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::CalendarEvent
            | EntityType::Initiative
            | EntityType::CrmPipeline
            | EntityType::Database
            | EntityType::DatabaseRow
            | EntityType::ExternalChat
            | EntityType::Form
            | EntityType::Harness
            | EntityType::ScheduledAction => {
                let access = self
                    .get_optimized_access(entity_id, user_id, entity_type)
                    .await?;
                match access {
                    Some(level) => Ok(EntityPermission::AccessLevel {
                        access_level: level,
                    }),
                    None => Err(AccessError::Unauthorized),
                }
            }
            EntityType::ForeignEntity => {
                let access = self.get_foreign_entity_access(entity_id, user_id).await?;
                match access {
                    Some(level) => Ok(EntityPermission::AccessLevel {
                        access_level: level,
                    }),
                    None => Err(AccessError::Unauthorized),
                }
            }
            EntityType::CrmCompany => {
                let access = self.get_crm_company_access(entity_id, user_id).await?;
                match access {
                    Some(access) => Ok(EntityPermission::AccessLevel {
                        access_level: access.access_level,
                    }),
                    None => Err(AccessError::Unauthorized),
                }
            }
            EntityType::CrmContact => {
                let access = self.get_crm_contact_access(entity_id, user_id).await?;
                match access {
                    Some(access) => Ok(EntityPermission::AccessLevel {
                        access_level: access.access_level,
                    }),
                    None => Err(AccessError::Unauthorized),
                }
            }
            EntityType::Channel => {
                let channel_uuid = Uuid::from_str(entity_id)
                    .map_err(|_| AccessError::BadRequest("Invalid channel ID format"))?;

                let result = self
                    .repo
                    .get_channel_role(&channel_uuid, user_id, user_org_id)
                    .await?;
                channel_role_result_to_permission(result)
            }
            // Ownership is the whole access model, so the only level this can
            // yield is `Owner` — a caller who is not the owner gets no row.
            // `ReminderAccessExtractor` builds the same receipt straight from
            // `get_access_level`; this arm is what lets a non-axum caller (an
            // AI tool) mint one without reimplementing that.
            EntityType::Reminder => {
                let access = self.repo.get_reminder_access(entity_id, user_id).await?;
                match access {
                    Some(access_level) => Ok(EntityPermission::AccessLevel { access_level }),
                    None => Err(AccessError::Unauthorized),
                }
            }
            _ => Err(AccessError::BadRequest("Unsupported entity type")),
        }
    }

    #[tracing::instrument(skip_all, fields(entity_count = entities.len()))]
    async fn get_entity_permissions(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        user_org_id: Option<i64>,
        entities: &[entity_kind::Entity<'_>],
    ) -> Vec<Result<EntityPermission, AccessError>> {
        let settled = self.batch_settled_permissions(user_id, entities).await;
        // Owned ids, so the lookups below borrow nothing from `entities`.
        let lookups = entities
            .iter()
            .zip(settled)
            .map(|(entity, settled)| (entity.entity_id.to_string(), entity.entity_type, settled))
            .collect::<Vec<_>>();

        stream::iter(
            lookups
                .into_iter()
                .map(|(entity_id, entity_type, settled)| async move {
                    match settled {
                        Some(permission) => permission,
                        None => {
                            self.get_entity_permission(
                                Some(user_id),
                                &entity_id,
                                entity_type,
                                user_org_id,
                            )
                            .await
                        }
                    }
                }),
        )
        .buffered(MAX_CONCURRENT_PERMISSION_LOOKUPS)
        .collect()
        .await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn get_crm_entity_permission_with_team(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        // Resolve permission, owning team, and team role from one ownership
        // lookup, so the team is the entity's owner (and the user is a member
        // of it) rather than the user's default team.
        let access = match entity_type {
            EntityType::CrmCompany => self.get_crm_company_access(entity_id, user_id).await?,
            EntityType::CrmContact => self.get_crm_contact_access(entity_id, user_id).await?,
            _ => {
                return Err(AccessError::BadRequest(
                    "get_crm_entity_permission_with_team supports only CRM entities",
                ));
            }
        };
        let access = access.ok_or(AccessError::Unauthorized)?;
        Ok((
            EntityPermission::AccessLevel {
                access_level: access.access_level,
            },
            access.team_id,
            access.team_role,
        ))
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn generate_import_pipeline_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        pipeline_id: Uuid,
    ) -> Result<ImportAccess<Result<EntityAccessReceipt<T>, AccessError>>, AccessError> {
        let found = self
            .repo
            .get_import_pipeline_access(pipeline_id, user_id)
            .await?;
        Ok(ImportAccess {
            membership: found.membership,
            access: found
                .access
                .ok_or(AccessError::Unauthorized)
                .and_then(|access_level| {
                    EntityAccessReceipt::try_new_authenticated_user(
                        MacroUserIdStr(user_id.clone().into_owned()),
                        Entity {
                            entity_id: pipeline_id.to_string(),
                            entity_type: EntityType::CrmPipeline,
                        },
                        EntityPermission::AccessLevel { access_level },
                    )
                }),
        })
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn get_import_crm_entity_permission_with_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entity_id: Uuid,
        entity_type: EntityType,
    ) -> Result<ImportAccess<Result<CrmPermissionWithTeam, AccessError>>, AccessError> {
        let found = match entity_type {
            EntityType::CrmCompany => {
                self.repo
                    .get_import_crm_company_access(entity_id, user_id)
                    .await?
            }
            EntityType::CrmContact => {
                self.repo
                    .get_import_crm_contact_access(entity_id, user_id)
                    .await?
            }
            _ => {
                return Err(AccessError::BadRequest(
                    "get_import_crm_entity_permission_with_team supports only CRM records",
                ));
            }
        };
        Ok(ImportAccess {
            membership: found.membership,
            access: found
                .access
                .map(|access| {
                    (
                        EntityPermission::AccessLevel {
                            access_level: access.access_level,
                        },
                        access.team_id,
                        access.team_role,
                    )
                })
                .ok_or(AccessError::Unauthorized),
        })
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip_all)]
    async fn merged_crm_company_ids(
        &self,
        company_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, AccessError> {
        self.repo.get_merged_crm_company_ids(company_ids).await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip_all)]
    async fn merged_crm_contact_ids(
        &self,
        contact_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Uuid>, AccessError> {
        self.repo.get_merged_crm_contact_ids(contact_ids).await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip_all)]
    async fn merged_crm_history_ids(
        &self,
        entities: &[(EntityType, String)],
    ) -> Result<crate::models::MergedCrmIds, AccessError> {
        self.repo.get_merged_crm_history_ids(entities).await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_users_by_entity(
        &self,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        self.users_by_entity(entity_id, entity_type, Freshness::Cached)
            .await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_users_by_entity_uncached(
        &self,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        self.users_by_entity(entity_id, entity_type, Freshness::Uncached)
            .await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_users_by_entity_at_least(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        min_level: AccessLevel,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        match entity_type {
            // Grants carry their level: one set-based read.
            EntityType::Document
            | EntityType::Chat
            | EntityType::Project
            | EntityType::AgentSession
            | EntityType::Initiative
            | EntityType::CrmPipeline
            | EntityType::Database
            | EntityType::ExternalChat
            | EntityType::Form => {
                let entity_id = parse_accessor_entity_id(entity_id)?;
                self.repo
                    .get_entity_users_at_least(&entity_id, entity_type, min_level)
                    .await
            }
            // A row's audience is its database's.
            EntityType::DatabaseRow => {
                let row_id = parse_accessor_entity_id(entity_id)?;
                match self.repo.get_database_row_database(&row_id).await? {
                    Some(database_id) => {
                        self.repo
                            .get_entity_users_at_least(
                                &database_id,
                                EntityType::Database,
                                min_level,
                            )
                            .await
                    }
                    None => Ok(Vec::new()),
                }
            }
            // Channels, calls, email threads, CRM and foreign entities derive
            // levels differently; ask each accessor's level.
            _ => {
                let mut admitted = Vec::new();
                for user in self
                    .get_users_by_entity_uncached(entity_id, entity_type)
                    .await?
                {
                    let level = self
                        .get_access_level(Some(&user.0), entity_id, entity_type)
                        .await?;
                    if level.is_some_and(|level| level >= min_level) {
                        admitted.push(user);
                    }
                }
                Ok(admitted)
            }
        }
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, principal_id))]
    async fn is_accessor(
        &self,
        principal_id: &str,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<bool, AccessError> {
        let principal = MacroUserIdStr::parse_from_str(principal_id)
            .map_err(|_| AccessError::BadRequest("invalid principal_id"))?;
        let principal = principal.as_ref();
        // Each arm mirrors the matching arm of `users_by_entity`, and none
        // reads a process cache.
        match entity_type {
            EntityType::Document
            | EntityType::Chat
            | EntityType::Project
            | EntityType::AgentSession
            | EntityType::Initiative
            | EntityType::CrmPipeline
            | EntityType::Database
            | EntityType::ExternalChat
            | EntityType::Form => {
                let entity_id = parse_accessor_entity_id(entity_id)?;
                self.repo
                    .is_entity_user(&entity_id, entity_type, principal)
                    .await
            }
            // An email thread's audience is its grants plus the inbox owner
            // and delegates. The owner lookup is not worth duplicating as an
            // exact query (a thread has one owner and few delegates), so after
            // the grant check misses, test membership in the listed set.
            EntityType::EmailThread => {
                let entity_id = parse_accessor_entity_id(entity_id)?;
                if self
                    .repo
                    .is_entity_user(&entity_id, entity_type, principal)
                    .await?
                {
                    return Ok(true);
                }
                Ok(contains_principal(
                    &self
                        .repo
                        .get_entity_users_uncached(&entity_id, entity_type)
                        .await?,
                    principal,
                ))
            }
            // CRM records reach their owning team under hidden-row rules, and
            // foreign entities their stored-for user or team. An exact query
            // would duplicate those rules, and the lists are one team at most,
            // so test membership in them.
            EntityType::CrmCompany | EntityType::CrmContact | EntityType::ForeignEntity => {
                let entity_id = parse_accessor_entity_id(entity_id)?;
                Ok(contains_principal(
                    &self
                        .repo
                        .get_entity_users_uncached(&entity_id, entity_type)
                        .await?,
                    principal,
                ))
            }
            EntityType::DatabaseRow => {
                let row_id = Uuid::parse_str(entity_id).map_err(|_| {
                    AccessError::BadRequest("invalid row_id for get_users_by_entity")
                })?;
                match self.repo.get_database_row_database(&row_id).await? {
                    Some(database_id) => {
                        self.repo
                            .is_entity_user(&database_id, EntityType::Database, principal)
                            .await
                    }
                    None => Ok(false),
                }
            }
            EntityType::Channel => {
                let channel_id = Uuid::parse_str(entity_id).map_err(|_| {
                    AccessError::BadRequest("invalid channel_id for get_users_by_entity")
                })?;
                self.repo.is_channel_user(&channel_id, principal).await
            }
            EntityType::Call => match self.resolve_call_channel_id(entity_id).await? {
                Some(channel_id) => self.repo.is_channel_user(&channel_id, principal).await,
                None => {
                    let call_id = Uuid::parse_str(entity_id).map_err(|_| {
                        AccessError::BadRequest("invalid call_id for get_users_by_entity")
                    })?;
                    self.repo
                        .is_direct_entity_user(&call_id, EntityType::Call, principal)
                        .await
                }
            },
            _ => Err(AccessError::BadRequest(
                "get_users_by_entity does not support this entity type",
            )),
        }
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_call_list_viewers(
        &self,
        call_id: &Uuid,
        reach: CallListReach,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        if reach == CallListReach::OwnGrant {
            return self
                .repo
                .get_direct_entity_users(call_id, EntityType::Call)
                .await;
        }

        // A share edit or deletion needs current grants, including team and
        // direct viewers who need not belong to the call's channel.
        let audiences = self
            .repo
            .get_entity_grant_audiences(std::slice::from_ref(call_id), EntityType::Call)
            .await?;
        Ok(audiences
            .into_iter()
            .flat_map(|audience| audience.users)
            .collect())
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_call_channel(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        self.repo.get_call_channel(call_id).await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_call_channel_by_channel_id(
        &self,
        channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        self.repo.get_call_channel_by_channel_id(channel_id).await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn get_user_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        self.repo.get_user_team(user_id).await
    }
}

impl<R: AccessRepository> ScheduledActionGrants for EntityAccessServiceImpl<R> {
    async fn accessible_scheduled_action_ids(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<Uuid>, AccessError> {
        self.repo.accessible_scheduled_action_ids(user_id).await
    }
}

/// Whether an audience lookup may use the adapter's process cache.
#[derive(Clone, Copy, Debug)]
enum Freshness {
    Cached,
    Uncached,
}

fn parse_accessor_entity_id(entity_id: &str) -> Result<Uuid, AccessError> {
    Uuid::parse_str(entity_id)
        .map_err(|_| AccessError::BadRequest("invalid entity_id for get_users_by_entity"))
}

fn contains_principal(users: &[MacroUserIdStr<'_>], principal: &str) -> bool {
    users.iter().any(|user| user.as_ref() == principal)
}

fn channel_role_result_to_permission(
    result: ChannelRoleResult,
) -> Result<EntityPermission, AccessError> {
    match result {
        ChannelRoleResult::Role(role) => Ok(EntityPermission::ChannelRole { role }),
        ChannelRoleResult::ViewOnly => Ok(EntityPermission::ChannelViewOnly),
        ChannelRoleResult::NoAccess => Err(AccessError::Unauthorized),
        ChannelRoleResult::NotFound => Err(AccessError::NotFound("Channel not found")),
    }
}

#[cfg(test)]
mod test;

// Commenters can prompt the agent; viewers can inspect the response. Parent
// ownership never confers session ownership or permission to delete it.
fn session_permission_from_parent(level: AccessLevel) -> AccessLevel {
    if level >= AccessLevel::Comment {
        AccessLevel::Edit
    } else {
        AccessLevel::View
    }
}

impl<R: AccessRepository> AccessiblePipelines for EntityAccessServiceImpl<R> {
    async fn accessible_pipelines(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<(Uuid, AccessLevel)>, AccessError> {
        self.repo.list_pipeline_access(user_id).await
    }

    async fn pipelines_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, AccessLevel>, AccessError> {
        self.repo.get_pipelines_access(ids, user_id).await
    }
}

/// Kinds whose users, as [`EntityAccessService::get_users_by_entity`] resolves
/// them, are exactly their `entity_access` grants, so one grouped lookup serves
/// any number of them. A kind whose audience adds anyone else (email owners, CRM
/// teams, channel members) must stay off this list; the grouped-audience
/// equivalence test runs every kind listed here.
pub const GRANT_AUDIENCE_KINDS: [EntityType; 9] = [
    EntityType::Document,
    EntityType::Chat,
    EntityType::Project,
    EntityType::AgentSession,
    EntityType::Initiative,
    EntityType::CrmPipeline,
    EntityType::Database,
    EntityType::ExternalChat,
    EntityType::Form,
];

impl<R: AccessRepository> EntityTeamAccess for EntityAccessServiceImpl<R> {
    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_teams_by_entity(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        min_level: Option<AccessLevel>,
    ) -> Result<Vec<Uuid>, AccessError> {
        let id = Uuid::parse_str(entity_id)
            .map_err(|_| AccessError::BadRequest("invalid entity_id for get_teams_by_entity"))?;
        // Each arm mirrors the same arm of `users_by_entity`: the teams that
        // hold, as a team, the access its users have.
        let mut teams = match entity_type {
            EntityType::ForeignEntity
            | EntityType::Document
            | EntityType::Chat
            | EntityType::Project
            | EntityType::EmailThread
            | EntityType::AgentSession
            | EntityType::Initiative
            | EntityType::CrmPipeline
            | EntityType::Database
            | EntityType::ExternalChat
            | EntityType::Form => {
                self.repo
                    .get_entity_granted_teams(&id, entity_type, min_level)
                    .await?
            }
            EntityType::DatabaseRow => match self.repo.get_database_row_database(&id).await? {
                Some(database_id) => {
                    self.repo
                        .get_entity_granted_teams(&database_id, EntityType::Database, min_level)
                        .await?
                }
                None => Vec::new(),
            },
            // Channels and CRM records carry no team-level grant: under an
            // access floor they reach no team.
            EntityType::Channel
            | EntityType::Call
            | EntityType::CrmCompany
            | EntityType::CrmContact
                if min_level.is_some() =>
            {
                Vec::new()
            }
            EntityType::Channel => self.repo.get_channel_team(&id).await?.into_iter().collect(),
            // A call outside a channel is reached only by its direct users.
            EntityType::Call => match self.resolve_call_channel_id(entity_id).await? {
                Some(channel_id) => self
                    .repo
                    .get_channel_team(&channel_id)
                    .await?
                    .into_iter()
                    .collect(),
                None => Vec::new(),
            },
            EntityType::CrmCompany | EntityType::CrmContact => self
                .repo
                .get_crm_entity_team(&id, entity_type)
                .await?
                .into_iter()
                .collect(),
            _ => {
                return Err(AccessError::BadRequest(
                    "get_teams_by_entity does not support this entity type",
                ));
            }
        };
        teams.sort_unstable();
        teams.dedup();
        Ok(teams)
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self, users), fields(user_count = users.len()))]
    async fn get_team_crm_viewers(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        team_id: Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        match entity_type {
            EntityType::CrmCompany | EntityType::CrmContact | EntityType::CrmPipeline
                if !users.is_empty() =>
            {
                let id = Uuid::parse_str(entity_id).map_err(|_| {
                    AccessError::BadRequest("invalid entity_id for get_team_crm_viewers")
                })?;
                self.repo
                    .get_crm_team_viewers(&id, entity_type, &team_id, users)
                    .await
            }
            _ => Ok(Vec::new()),
        }
    }
}

impl<R: AccessRepository> EntityAudienceLookup for EntityAccessServiceImpl<R> {
    #[tracing::instrument(
        err(level = Level::DEBUG),
        skip(self, entity_ids),
        fields(entity_count = entity_ids.len())
    )]
    async fn get_entity_audiences(
        &self,
        entity_type: EntityType,
        entity_ids: &[&str],
    ) -> Result<Vec<EntityAudience>, AccessError> {
        if entity_type == EntityType::Call {
            let mut audiences = Vec::with_capacity(entity_ids.len());
            for entity_id in entity_ids {
                let Ok(call_id) = Uuid::parse_str(entity_id) else {
                    continue;
                };
                let Some(call) = self.repo.get_call_channel(&call_id).await? else {
                    continue;
                };
                let users = self
                    .get_call_list_viewers(&call_id, call.list_reach())
                    .await?;
                audiences.push(EntityAudience {
                    entity_ids: vec![entity_id.to_string()],
                    users,
                });
            }
            return Ok(audiences);
        }
        if !GRANT_AUDIENCE_KINDS.contains(&entity_type) {
            let mut audiences = Vec::with_capacity(entity_ids.len());
            for entity_id in entity_ids {
                let users = self.get_users_by_entity(entity_id, entity_type).await?;
                audiences.push(EntityAudience {
                    entity_ids: vec![entity_id.to_string()],
                    users,
                });
            }
            return Ok(audiences);
        }

        // An id that is not a UUID can hold no `entity_access` grant, so it has
        // no users: leave it out rather than fail the other ids. The repository
        // answers with canonical ids, so remember every spelling a caller used.
        let mut spellings: HashMap<String, Vec<&str>> = HashMap::with_capacity(entity_ids.len());
        let mut ids = Vec::with_capacity(entity_ids.len());
        let mut invalid_count = 0_usize;
        for entity_id in entity_ids {
            let Ok(id) = Uuid::parse_str(entity_id) else {
                invalid_count += 1;
                continue;
            };
            let entity_spellings = spellings.entry(id.to_string()).or_insert_with(|| {
                ids.push(id);
                Vec::new()
            });
            if !entity_spellings.contains(entity_id) {
                entity_spellings.push(entity_id);
            }
        }
        if invalid_count > 0 {
            tracing::warn!(
                %entity_type,
                invalid_count,
                "leaving out entity ids that are not UUIDs"
            );
        }

        let spelled = |canonical_ids: Vec<String>| -> Vec<String> {
            canonical_ids
                .iter()
                .filter_map(|id| spellings.get(id))
                .flatten()
                .map(|spelling| spelling.to_string())
                .collect()
        };

        // A single entity usually keeps its cached per-entity lookup.
        // Initiative patches also need the current TEAM link audience.
        if let [id] = ids.as_slice()
            && entity_type != EntityType::Initiative
        {
            let canonical_id = id.to_string();
            let users = self.get_users_by_entity(&canonical_id, entity_type).await?;
            return Ok(vec![EntityAudience {
                entity_ids: spelled(vec![canonical_id]),
                users,
            }]);
        }
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let audiences = self
            .repo
            .get_entity_grant_audiences(&ids, entity_type)
            .await?;
        Ok(audiences
            .into_iter()
            .map(|audience| EntityAudience {
                entity_ids: spelled(audience.entity_ids),
                users: audience.users,
            })
            .collect())
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_current_channel_users(
        &self,
        channel_id: &str,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        let channel_id = Uuid::parse_str(channel_id).map_err(|_| {
            AccessError::BadRequest("invalid channel_id for get_current_channel_users")
        })?;
        self.repo.get_current_channel_users(&channel_id).await
    }

    #[tracing::instrument(err(level = Level::DEBUG), skip(self))]
    async fn get_current_entity_users(
        &self,
        entity_type: EntityType,
        entity_id: &str,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        if entity_type == EntityType::Channel {
            return self.get_current_channel_users(entity_id).await;
        }
        if !GRANT_AUDIENCE_KINDS.contains(&entity_type) {
            return self.get_users_by_entity(entity_id, entity_type).await;
        }
        // An id that is not a UUID can hold no grant.
        let Ok(id) = Uuid::parse_str(entity_id) else {
            return Ok(Vec::new());
        };
        // The grouped lookup has no cache, unlike the per-entity one.
        Ok(self
            .repo
            .get_entity_grant_audiences(&[id], entity_type)
            .await?
            .into_iter()
            .flat_map(|audience| audience.users)
            .collect())
    }
}

impl<R: AccessRepository> crate::ports::EntityShareProvenanceLookup for EntityAccessServiceImpl<R> {
    #[tracing::instrument(
        err(level = Level::DEBUG),
        skip(self, user_id, entities),
        fields(entity_count = entities.len())
    )]
    async fn get_entities_share_provenance(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entities: &[(Uuid, EntityType)],
    ) -> Result<Vec<crate::models::EntityShareProvenance>, AccessError> {
        if entities.len() > crate::models::MAX_SHARE_PROVENANCE_ENTITIES {
            return Err(AccessError::BadRequest(
                "share provenance request exceeds maximum batch size",
            ));
        }
        if entities.is_empty() {
            return Ok(Vec::new());
        }
        self.repo
            .get_entities_share_provenance(user_id, entities)
            .await
    }
}

impl<R: AccessRepository> crate::ports::OutsideTeamPeopleLookup for EntityAccessServiceImpl<R> {
    #[tracing::instrument(err(level = Level::DEBUG), skip(self, receipt), fields(entity_type = %receipt.entity().entity_type))]
    async fn get_outside_team_people(
        &self,
        receipt: &EntityAccessReceipt<crate::models::EditAccessLevel>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        let viewer = receipt.get_authenticated_user()?;
        let entity = receipt.entity();
        match entity.entity_type {
            EntityType::Document | EntityType::Initiative => {}
            _ => {
                return Err(AccessError::BadRequest(
                    "only documents and projects list people outside the team",
                ));
            }
        }
        // An id that is not a UUID can hold no grant.
        let Ok(entity_id) = Uuid::parse_str(&entity.entity_id) else {
            return Ok(Vec::new());
        };
        self.repo
            .get_outside_team_people(
                &viewer.0,
                entity_id,
                entity.entity_type,
                crate::models::MAX_OUTSIDE_TEAM_PEOPLE,
            )
            .await
    }
}
