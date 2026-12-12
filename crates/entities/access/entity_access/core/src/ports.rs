//! Port definitions for entity access.
//!
//! These traits define the contracts that adapters must implement.

use super::models::EntityType;
use crate::models::{
    AccessError, AccessLevel, AgentSessionParent, BotAccessScope, BotId, CallChannelInfo,
    CallListReach, ChannelRoleResult, CrmEntityAccess, CrmPermissionWithTeam, EditAccessLevel,
    EmailThreadsAccess, EntityAccessReceipt, EntityAudience, EntityPermission,
    EntityShareProvenance, ImportAccess, MergedCrmIds, RequiredPermission, TeamRole, UserTeamInfo,
    ViewAccessLevel,
};
#[cfg(feature = "explain_binary")]
use crate::models::{AccessExplanation, AccessGrant};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr};
use std::{
    collections::{HashMap, HashSet},
    future::Future,
};
use uuid::Uuid;

/// Repository for accessing entity permissions from the database.
///
/// This trait abstracts database operations for checking user access to entities.
/// All methods query the database directly - no HTTP calls to external services.
pub trait AccessRepository: Clone + Send + Sync + 'static {
    /// Get the highest access level a user has for a document.
    fn get_document_access(
        &self,
        document_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// The highest access level a signed-in user has on each requested
    /// document, keyed by the id as given; documents without access are left
    /// out. Each answer is the one [`Self::get_document_access`] gives.
    fn get_documents_access(
        &self,
        document_ids: &[String],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<HashMap<String, AccessLevel>, AccessError>> + Send;

    /// Viewer-relative share provenance for each requested `(entity_id, entity_type)`
    /// pair that the viewer holds a grant on. Entities with no viewer grant are omitted.
    fn get_entities_share_provenance(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entities: &[(Uuid, EntityType)],
    ) -> impl Future<Output = Result<Vec<EntityShareProvenance>, AccessError>> + Send;

    /// The people outside `viewer`'s team who can open one entity: those it
    /// is shared with by name, and the active members of the channels it is
    /// shared into that `viewer` is an active member of too. Agents,
    /// deactivated accounts and `viewer` are left out; named grants first,
    /// the newest first, at most `limit`.
    fn get_outside_team_people(
        &self,
        viewer: &MacroUserId<Lowercase<'_>>,
        entity_id: Uuid,
        entity_type: EntityType,
        limit: u8,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// Get the highest access level a user has for a chat.
    fn get_chat_access(
        &self,
        chat_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Get the highest access level a user has for a project.
    fn get_project_access(
        &self,
        project_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Get the highest access level a user has for an email thread.
    fn get_thread_access(
        &self,
        thread_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// The highest access level a signed-in user has on each requested email
    /// thread; threads without access are left out. Each answer is the one
    /// [`Self::get_thread_access`] gives. A part of the check that fails
    /// lists its threads as failed and leaves the others' answers; `Err`
    /// means no thread was answered.
    fn get_threads_access(
        &self,
        thread_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<EmailThreadsAccess, AccessError>> + Send;

    /// Get owner or explicitly delegated-inbox access to a calendar event.
    fn get_calendar_event_access(
        &self,
        event_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Return the requested email threads owned by, or inbox-delegated to, a user.
    fn get_owned_email_thread_ids(
        &self,
        thread_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<Uuid>, AccessError>> + Send;

    /// Get the highest access level a user has for a call.
    fn get_call_access(
        &self,
        call_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Get the highest access level a user has for an agent session.
    fn get_agent_session_access(
        &self,
        agent_session_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Get the highest access level a user has for an initiative.
    fn get_initiative_access(
        &self,
        initiative_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Highest grant the caller's sources hold on one scheduled action.
    ///
    /// A non-uuid id is not a routine, so the lookup returns `None`.
    fn get_scheduled_action_access(
        &self,
        scheduled_action_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Live scheduled action ids the caller's sources can manage.
    fn accessible_scheduled_action_ids(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<Uuid>, AccessError>> + Send;

    /// Supported parent owning an agent session's still-live originating message thread.
    /// This is a persisted relationship, not a caller-supplied grant.
    fn get_agent_session_parent(
        &self,
        agent_session_id: &str,
    ) -> impl Future<Output = Result<Option<AgentSessionParent>, AccessError>> + Send;

    /// Whether a session row exists at all, for anyone.
    ///
    /// Asked only once a viewer has turned out to hold no grant, to tell
    /// "there is no such session" apart from "this one is not yours". The two
    /// used to answer alike, which made a session read before its create had
    /// landed - and a session that had since been deleted - indistinguishable
    /// from a refusal.
    fn agent_session_exists(
        &self,
        agent_session_id: &str,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;

    /// Highest grant on a CRM pipeline.
    fn get_pipeline_access(
        &self,
        id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// All pipeline grants for the caller's current sharing sources.
    fn list_pipeline_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<(Uuid, AccessLevel)>, AccessError>> + Send;

    /// Highest grant on each of `ids` for the caller's current sharing
    /// sources, reading only those pipelines' grants. Pipelines without a
    /// grant are left out.
    fn get_pipelines_access(
        &self,
        ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<HashMap<Uuid, AccessLevel>, AccessError>> + Send;

    /// Get the highest access level a user has for a database.
    fn get_database_access(
        &self,
        database_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// The highest access level a user has on every database they can reach,
    /// ordered by database id.
    fn list_database_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<(Uuid, AccessLevel)>, AccessError>> + Send;

    /// [`Self::get_database_access`] for each of `database_ids` a grant
    /// reaches, in one read. Databases without a grant are left out.
    fn get_databases_access(
        &self,
        database_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<HashMap<Uuid, AccessLevel>, AccessError>> + Send;

    /// Get the highest access level a user has for a database row, which is
    /// their access to the row's database.
    fn get_database_row_access(
        &self,
        row_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Highest grant on each requested row's database. Rows without grants are omitted.
    fn get_database_rows_access(
        &self,
        row_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<HashMap<Uuid, AccessLevel>, AccessError>> + Send;

    /// Get the highest access level a user has for a form: their grants, plus
    /// View for anyone (signed in or not) while the form's audience is public
    /// and it is not trashed.
    fn get_form_access(
        &self,
        form_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// The user's grants on each of `form_ids`, in one read. Forms without
    /// a grant, public ones included, are left out.
    fn get_forms_access(
        &self,
        form_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<HashMap<Uuid, AccessLevel>, AccessError>> + Send;

    /// Resolve who may use a runtime.
    fn get_harness_access(
        &self,
        harness_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Resolve ordinary shares on an external chat.
    fn get_external_chat_access(
        &self,
        form_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// The highest access level a user's grants hold on every live form they
    /// reach, ordered by form id. A public audience alone never lists a form,
    /// and trashed forms are left out.
    fn list_form_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<(Uuid, AccessLevel)>, AccessError>> + Send;

    /// Get the access level a user has for a reminder.
    ///
    /// A reminder is never shared, so this is ownership and nothing else:
    /// [`AccessLevel::Owner`] for the user who set it, `None` for everyone
    /// else and for a reminder that does not exist.
    fn get_reminder_access(
        &self,
        reminder_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Get the highest access level available to a bot in its owning team's
    /// scope for a document, chat, project, email thread, or call.
    ///
    /// Team scope includes the team, its team channels, the bot principal, and
    /// channels in which the bot is an active participant. Email-thread
    /// ownership and inbox delegation are intentionally excluded.
    fn get_team_entity_access(
        &self,
        bot_id: BotId,
        team_id: Uuid,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Get a bot's channel permission while operating in its owning team's scope.
    ///
    /// Active bot participation grants the stored role in any channel. Without
    /// participation, only a channel owned by the scoped team grants view-only
    /// access.
    fn get_team_channel_role(
        &self,
        channel_id: &Uuid,
        team_id: Uuid,
        bot_id: BotId,
    ) -> impl Future<Output = Result<ChannelRoleResult, AccessError>> + Send;

    /// Check whether a scoped team or bot-principal source pair grants access
    /// to a foreign entity.
    fn has_team_foreign_entity_access(
        &self,
        foreign_entity_id: &str,
        team_id: Uuid,
        bot_id: BotId,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;

    /// Get member-equivalent access to a visible CRM company owned by the
    /// scoped team.
    fn get_team_crm_company_access(
        &self,
        company_id: &str,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Option<CrmEntityAccess>, AccessError>> + Send;

    /// Get member-equivalent access to a visible CRM contact owned by the
    /// scoped team. Hidden contacts and contacts of hidden companies are
    /// excluded.
    fn get_team_crm_contact_access(
        &self,
        contact_id: &str,
        team_id: Uuid,
    ) -> impl Future<Output = Result<Option<CrmEntityAccess>, AccessError>> + Send;

    /// Check whether a user has access to a foreign entity.
    ///
    /// Foreign entity access is boolean because it only maps to [`AccessLevel::View`]
    /// at the service layer.
    fn has_foreign_entity_access(
        &self,
        foreign_entity_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;

    /// Get the access level a user has for a CRM company, with the company's
    /// owning `team_id`.
    ///
    /// Access derives from the user's role on the team that owns the company:
    /// `Owner` → [`AccessLevel::Owner`], `Admin` and `Member` →
    /// [`AccessLevel::Edit`]. Hidden companies are invisible to plain members
    /// (returns `None`) but reachable by admins and owners. The returned
    /// `team_id` is the company's owning team and `team_role` the user's role
    /// on it, both resolved from the same row that grants access.
    fn get_crm_company_access(
        &self,
        company_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<CrmEntityAccess>, AccessError>> + Send;

    /// The caller's team membership and their highest grant on a CRM
    /// pipeline, from one statement; see [`ImportAccess`].
    fn get_import_pipeline_access(
        &self,
        pipeline_id: Uuid,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<ImportAccess<Option<AccessLevel>>, AccessError>> + Send;

    /// The caller's team membership and their access to a CRM company, from
    /// one statement, decided as [`Self::get_crm_company_access`] decides it.
    fn get_import_crm_company_access(
        &self,
        company_id: Uuid,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<ImportAccess<Option<CrmEntityAccess>>, AccessError>> + Send;

    /// The caller's team membership and their access to a CRM contact, from
    /// one statement, decided as [`Self::get_crm_contact_access`] decides it.
    fn get_import_crm_contact_access(
        &self,
        contact_id: Uuid,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<ImportAccess<Option<CrmEntityAccess>>, AccessError>> + Send;

    /// The company each merged company's old id names now, for the ids a
    /// merge retired. Grants nothing.
    fn get_merged_crm_company_ids(
        &self,
        company_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, Uuid>, AccessError>> + Send;

    /// The contact each merged contact's old id names now, for the ids a
    /// merge retired. Grants nothing.
    fn get_merged_crm_contact_ids(
        &self,
        contact_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, Uuid>, AccessError>> + Send;

    /// Retired company/contact ids whose current records are in `entities`.
    /// This inverse alias lookup grants nothing.
    fn get_merged_crm_history_ids(
        &self,
        entities: &[(EntityType, String)],
    ) -> impl Future<Output = Result<MergedCrmIds, AccessError>> + Send;

    /// Get the access level a user has for a CRM contact, with the contact's
    /// owning `team_id` (its parent company's team).
    ///
    /// Access derives from the user's role on the team that owns the contact's
    /// parent company, with the same role-to-level mapping as
    /// [`Self::get_crm_company_access`]. Hidden contacts (or contacts whose
    /// parent company is hidden) are invisible to plain members.
    fn get_crm_contact_access(
        &self,
        contact_id: &str,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
    ) -> impl Future<Output = Result<Option<CrmEntityAccess>, AccessError>> + Send;

    /// [`Self::get_crm_company_access`] for many companies, keyed by company
    /// id; companies without access are left out. Implementations may answer
    /// in one lookup; the default checks one company at a time.
    fn get_crm_companies_access(
        &self,
        company_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<HashMap<Uuid, CrmEntityAccess>, AccessError>> + Send {
        async move {
            let mut access = HashMap::with_capacity(company_ids.len());
            for id in company_ids {
                if let Some(level) = self
                    .get_crm_company_access(&id.to_string(), Some(user_id))
                    .await?
                {
                    access.insert(*id, level);
                }
            }
            Ok(access)
        }
    }

    /// [`Self::get_crm_contact_access`] for many contacts, keyed by contact
    /// id; contacts without access are left out. Implementations may answer
    /// in one lookup; the default checks one contact at a time.
    fn get_crm_contacts_access(
        &self,
        contact_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<HashMap<Uuid, CrmEntityAccess>, AccessError>> + Send {
        async move {
            let mut access = HashMap::with_capacity(contact_ids.len());
            for id in contact_ids {
                if let Some(level) = self
                    .get_crm_contact_access(&id.to_string(), Some(user_id))
                    .await?
                {
                    access.insert(*id, level);
                }
            }
            Ok(access)
        }
    }

    /// The foreign entities among `foreign_entity_ids` the user has access to,
    /// each decided as [`Self::has_foreign_entity_access`] decides it.
    /// Implementations may answer in one lookup; the default checks one
    /// entity at a time.
    fn foreign_entities_with_access(
        &self,
        foreign_entity_ids: &[Uuid],
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<HashSet<Uuid>, AccessError>> + Send {
        async move {
            let mut granted = HashSet::new();
            for id in foreign_entity_ids {
                if self
                    .has_foreign_entity_access(&id.to_string(), Some(user_id))
                    .await?
                {
                    granted.insert(*id);
                }
            }
            Ok(granted)
        }
    }

    /// Current visible CRM records among a bounded set of entity keys.
    /// Adapters may share membership and pipeline-source reads across the batch.
    fn visible_crm_entities(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> impl Future<Output = Result<HashSet<(EntityType, String)>, AccessError>> + Send {
        async move {
            let mut visible = HashSet::new();
            for (kind, id) in entities {
                let allowed = match kind {
                    EntityType::CrmCompany => {
                        self.get_crm_company_access(id, Some(user)).await?.is_some()
                    }
                    EntityType::CrmContact => {
                        self.get_crm_contact_access(id, Some(user)).await?.is_some()
                    }
                    EntityType::CrmPipeline => {
                        self.get_pipeline_access(id, Some(user)).await?.is_some()
                    }
                    _ => false,
                };
                if allowed {
                    visible.insert((*kind, id.clone()));
                }
            }
            Ok(visible)
        }
    }

    /// Check if a user is a member of the specified channels.
    ///
    /// Returns the subset of channel_ids that the user is a participant of.
    fn check_user_channel_membership(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        channel_ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<Uuid>, AccessError>> + Send;

    /// Get the user's role in a channel.
    ///
    /// Returns a [`ChannelRoleResult`] that distinguishes between:
    /// - User has an active participant role (considering channel type rules)
    /// - User has view-only access without an active participant role
    /// - Channel exists but user has no access
    /// - Channel does not exist
    fn get_channel_role(
        &self,
        channel_id: &Uuid,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        user_org_id: Option<i64>,
    ) -> impl Future<Output = Result<ChannelRoleResult, AccessError>> + Send;

    /// The highest access level a user holds on a document, email thread or
    /// call through a relationship with it: ownership, a share, a team,
    /// project or channel grant, or a team link. An anyone-with-the-link
    /// share grants nothing here. Other entity types are a bad request.
    ///
    /// Only the database-backed repository answers it; others fail loudly.
    fn get_relationship_access(
        &self,
        _entity_id: &Uuid,
        _entity_type: EntityType,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send {
        async {
            Err(AccessError::internal(
                "this repository does not check relationship access",
            ))
        }
    }

    /// The user's role in a channel from their relationship with it, as
    /// [`Self::get_channel_role`] decides it without a public channel's open
    /// membership or an organization default: an active participant's role, or
    /// view-only for a member of a team channel's team.
    ///
    /// Only the database-backed repository answers it; others fail loudly.
    fn get_channel_relationship_role(
        &self,
        _channel_id: &Uuid,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<ChannelRoleResult, AccessError>> + Send {
        async {
            Err(AccessError::internal(
                "this repository does not check relationship access",
            ))
        }
    }

    /// Gets all the user's that have access to a given entity.
    fn get_entity_users(
        &self,
        entity_id: &uuid::Uuid,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// [`Self::get_entity_users`] without the adapter's process cache, so a
    /// grant change is visible to the next call.
    fn get_entity_users_uncached(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// Gets the users each entity's `entity_access` grants reach (direct users, team
    /// members, and active channel participants), the same users
    /// [`Self::get_entity_users`] returns for an entity of a type without a special
    /// audience. Entities granted to the same sources share one audience; entities
    /// without grants are left out.
    fn get_entity_grant_audiences(
        &self,
        entity_ids: &[Uuid],
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Vec<EntityAudience>, AccessError>> + Send;

    /// Get direct user grants only, excluding inherited channel, team, and project access.
    fn get_direct_entity_users(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// Whether `principal_id` is an explicit accessor of an entity through its
    /// `entity_access` rows: a direct `user` grant, an active participant of a
    /// granting channel, or a member of a granting team. This is the exact
    /// test for membership in [`Self::get_entity_users`]'s generic union; it
    /// does not cover email-thread owners or CRM and foreign-entity rules.
    ///
    /// `principal_id` is a canonical, lowercased `macro|<email>`. Stored ids
    /// match case-insensitively, the way [`MacroUserIdStr`] parses them.
    fn is_entity_user(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        principal_id: &str,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;

    /// The teams an entity's own grants name, uncached: `team` grants, and
    /// grants to a channel a team owns (a team channel), at `min_level` or
    /// above when given. Not the teams of the entity's individual accessors.
    fn get_entity_granted_teams(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        min_level: Option<AccessLevel>,
    ) -> impl Future<Output = Result<Vec<Uuid>, AccessError>> + Send;

    /// The team that owns a team channel; `None` for any other channel.
    fn get_channel_team(
        &self,
        channel_id: &Uuid,
    ) -> impl Future<Output = Result<Option<Uuid>, AccessError>> + Send;

    /// The team owning a CRM company or contact, when at least one member
    /// may see it (CRM access, and admins only for a hidden record); `None`
    /// otherwise or when it is missing.
    fn get_crm_entity_team(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Option<Uuid>, AccessError>> + Send;

    /// Of `users`, the members of `team_id` who may see a CRM company,
    /// contact or pipeline through that team: CRM access (`crm_access`, or a
    /// role above member), and admins and owners only for a hidden company or
    /// contact.
    fn get_crm_team_viewers(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        team_id: &Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// The members of [`Self::get_entity_users`]'s generic union reached
    /// through a grant at `min_level` or above, in one read, uncached.
    fn get_entity_users_at_least(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        min_level: AccessLevel,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// Whether `principal_id` holds a direct `user` grant on an entity, not
    /// inherited from a project: membership in [`Self::get_direct_entity_users`].
    /// `principal_id` matches as in [`Self::is_entity_user`].
    fn is_direct_entity_user(
        &self,
        entity_id: &Uuid,
        entity_type: EntityType,
        principal_id: &str,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;

    /// Whether `principal_id` is an active participant of a channel:
    /// membership in [`Self::get_channel_users`]. `principal_id` matches as in
    /// [`Self::is_entity_user`].
    fn is_channel_user(
        &self,
        channel_id: &Uuid,
        principal_id: &str,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;

    /// Get all active participant user IDs in a channel. Implementations may
    /// answer from a cache a few seconds old.
    fn get_channel_users(
        &self,
        channel_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// Get all active participant user IDs in a channel, read now rather than
    /// from any cache [`Self::get_channel_users`] keeps.
    fn get_current_channel_users(
        &self,
        channel_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// Resolve a call ID to its channel ID and share permission ID.
    ///
    /// Resolves the durable identity for native and imported calls.
    /// Returns `None` if the call entity does not exist.
    fn get_call_channel(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Option<CallChannelInfo>, AccessError>> + Send;

    /// The database a row's table belongs to; `None` for a row that does not
    /// exist.
    fn get_database_row_database(
        &self,
        row_id: &Uuid,
    ) -> impl Future<Output = Result<Option<Uuid>, AccessError>> + Send;

    /// Resolve a channel ID to the call's channel info and share permission ID.
    ///
    /// Checks both the `calls` table (active calls) and the `call_records` table
    /// (archived calls). Returns `None` if no call exists for the channel.
    fn get_call_channel_by_channel_id(
        &self,
        channel_id: &Uuid,
    ) -> impl Future<Output = Result<Option<CallChannelInfo>, AccessError>> + Send;

    /// Look up the single team a user belongs to and the role they hold.
    ///
    /// Returns `None` if the user does not belong to any team. If the user is in
    /// more than one team (which is not expected), the highest-privileged role
    /// is returned.
    fn get_user_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Option<UserTeamInfo>, AccessError>> + Send;
}

/// Scheduled actions the user can reach through any of their sources
/// (user id, active channels, teams). Source resolution stays inside entity_access.
pub trait ScheduledActionGrants: Send + Sync + 'static {
    /// Ids of live scheduled actions `user_id` can manage.
    fn accessible_scheduled_action_ids(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<Uuid>, AccessError>> + Send;
}

/// Repository that returns labeled grant paths instead of a collapsed level.
#[cfg(feature = "explain_binary")]
pub trait ExplainAccessRepository: Clone + Send + Sync + 'static {
    /// List every grant path that gives `user_id` access to the entity.
    ///
    /// Returns an empty list when the user has no access. Unsupported entity
    /// types are rejected by [`ExplainAccessService`], not here.
    fn list_access_grants(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Vec<AccessGrant>, AccessError>> + Send;
}

/// Service that explains how a user can reach an entity.
#[cfg(feature = "explain_binary")]
pub trait ExplainAccessService: Clone + Send + Sync + 'static {
    /// Explain every grant path for `user_id` on the entity.
    ///
    /// Empty grants and `effective: None` mean no access. That is success.
    /// [`AccessError::BadRequest`] is reserved for unsupported types and
    /// malformed ids.
    fn explain_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<AccessExplanation, AccessError>> + Send;
}

/// Service for checking entity access levels.
///
/// This service orchestrates access checks using the repository.
pub trait EntityAccessService: Clone + Send + Sync + 'static {
    /// Generates an [`EntityAccessReceipt<T>`] for a given entity and user.
    ///
    /// The type parameter `T` specifies the minimum permission required.
    /// Returns an error if the user does not satisfy that requirement.
    fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<EntityAccessReceipt<T>, AccessError>> + Send;

    /// Generates an [`EntityAccessReceipt<T>`] only from the user's
    /// relationship with a document, email thread, call or channel:
    /// ownership, a share, a team, project or channel grant, a team link, or
    /// channel participation (view-only for a member of a team channel's
    /// team). Never from an anyone-with-the-link share or a public channel's
    /// open membership, so knowing an entity's id is never enough. For work
    /// that acts for a user who did not open the entity, such as a routine
    /// started by an event on it. Other entity types are a bad request.
    ///
    /// Only the database-backed service answers it; others fail loudly.
    fn generate_relationship_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _entity_id: &Uuid,
        _entity_type: EntityType,
    ) -> impl Future<Output = Result<EntityAccessReceipt<T>, AccessError>> + Send {
        async {
            Err(AccessError::internal(
                "this access service does not check relationship access",
            ))
        }
    }

    /// Visible CRM entity keys under the same current policy as individual view receipts.
    fn visible_crm_entities(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> impl Future<Output = Result<HashSet<(EntityType, String)>, AccessError>> + Send {
        async move {
            let mut visible = HashSet::new();
            for (kind, id) in entities {
                if !matches!(
                    kind,
                    EntityType::CrmCompany | EntityType::CrmContact | EntityType::CrmPipeline
                ) {
                    continue;
                }
                match self
                    .generate_entity_access_receipt::<ViewAccessLevel>(user, None, id, *kind)
                    .await
                {
                    Ok(_) => {
                        visible.insert((*kind, id.clone()));
                    }
                    Err(
                        AccessError::Unauthorized
                        | AccessError::UnauthorizedWithMessage(_)
                        | AccessError::NotFound(_)
                        | AccessError::BadRequest(_),
                    ) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(visible)
        }
    }

    /// The CRM keys among `entities` whose recorded activity the user can see
    /// now. A company or contact merged into another keeps its activity under
    /// its old id, visible while the record it was merged into is: access is
    /// checked on that record's id only, as [`Self::current_entity_id`] asks.
    fn visible_crm_history(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> impl Future<Output = Result<HashSet<(EntityType, String)>, AccessError>> + Send {
        async move {
            let merged = self.merged_crm_entity_ids(entities).await?;
            let now: Vec<_> = entities
                .iter()
                .map(|(kind, id)| (*kind, merged.current(*kind, id)))
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            let visible = self.visible_crm_entities(user, &now).await?;
            Ok(entities
                .iter()
                .filter(|(kind, id)| visible.contains(&(*kind, merged.current(*kind, id))))
                .cloned()
                .collect())
        }
    }

    /// Sources for a current CRM record's history, including its own id.
    /// Authorize the requested records exactly before finding their retired
    /// ids: an old id alone must never open a record's history.
    fn visible_crm_history_sources(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        entities: &[(EntityType, String)],
    ) -> impl Future<Output = Result<MergedCrmIds, AccessError>> + Send {
        async move {
            let visible: Vec<_> = self
                .visible_crm_entities(user, entities)
                .await?
                .into_iter()
                .collect();
            let mut sources = self.merged_crm_history_ids(&visible).await?;
            for (kind, id) in visible {
                if let Ok(id) = id.parse() {
                    sources.insert(kind, id, id);
                }
            }
            Ok(sources)
        }
    }

    /// Mint view receipts for a distinct batch of email thread IDs.
    ///
    /// Implementations may override this to share authorization work across
    /// the batch. The default preserves correctness for test and alternate
    /// adapters by delegating to the single-entity API.
    fn generate_email_thread_view_access_receipts<'a>(
        &'a self,
        user_id: &'a MacroUserId<Lowercase<'_>>,
        user_org_id: Option<i64>,
        thread_ids: &'a [String],
    ) -> impl Future<
        Output = HashMap<String, Result<EntityAccessReceipt<ViewAccessLevel>, AccessError>>,
    > + Send
    + 'a {
        async move {
            let mut receipts = HashMap::with_capacity(thread_ids.len());
            for thread_id in thread_ids {
                receipts.insert(
                    thread_id.clone(),
                    self.generate_entity_access_receipt::<ViewAccessLevel>(
                        user_id,
                        user_org_id,
                        thread_id,
                        EntityType::EmailThread,
                    )
                    .await,
                );
            }
            receipts
        }
    }

    /// View receipts for the documents a signed-in user can view, keyed by the
    /// id as given. Each document is decided as
    /// [`Self::generate_entity_access_receipt`] decides it: refused, missing
    /// and malformed documents are left out, and a failed check fails the
    /// call. Implementations may share access lookups; the default checks one
    /// document at a time.
    fn generate_document_view_access_receipts<'a>(
        &'a self,
        user_id: &'a MacroUserId<Lowercase<'_>>,
        document_ids: &'a [String],
    ) -> impl Future<
        Output = Result<HashMap<String, EntityAccessReceipt<ViewAccessLevel>>, AccessError>,
    > + Send
    + 'a {
        async move {
            let mut receipts = HashMap::with_capacity(document_ids.len());
            for document_id in document_ids {
                match self
                    .generate_entity_access_receipt::<ViewAccessLevel>(
                        user_id,
                        None,
                        document_id,
                        EntityType::Document,
                    )
                    .await
                {
                    Ok(receipt) => {
                        receipts.insert(document_id.clone(), receipt);
                    }
                    Err(
                        AccessError::Unauthorized
                        | AccessError::UnauthorizedWithMessage(_)
                        | AccessError::NotFound(_)
                        | AccessError::BadRequest(_),
                    ) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(receipts)
        }
    }

    /// View receipts for the CRM companies, CRM contacts and foreign entities
    /// a signed-in user can view, keyed by the entity as given. Each is
    /// decided as [`Self::generate_entity_access_receipt`] decides it:
    /// refused, missing and malformed ones are left out, as are entities of
    /// other types, and a failed check fails the call. Implementations may
    /// share access lookups; the default checks one entity at a time.
    fn generate_record_view_access_receipts<'a>(
        &'a self,
        user_id: &'a MacroUserId<Lowercase<'_>>,
        entities: &'a [(EntityType, String)],
    ) -> impl Future<
        Output = Result<
            HashMap<(EntityType, String), EntityAccessReceipt<ViewAccessLevel>>,
            AccessError,
        >,
    > + Send
    + 'a {
        async move {
            let mut receipts = HashMap::with_capacity(entities.len());
            for (entity_type, entity_id) in entities {
                if !matches!(
                    entity_type,
                    EntityType::CrmCompany | EntityType::CrmContact | EntityType::ForeignEntity
                ) {
                    continue;
                }
                match self
                    .generate_entity_access_receipt::<ViewAccessLevel>(
                        user_id,
                        None,
                        entity_id,
                        *entity_type,
                    )
                    .await
                {
                    Ok(receipt) => {
                        receipts.insert((*entity_type, entity_id.clone()), receipt);
                    }
                    Err(
                        AccessError::Unauthorized
                        | AccessError::UnauthorizedWithMessage(_)
                        | AccessError::NotFound(_)
                        | AccessError::BadRequest(_),
                    ) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(receipts)
        }
    }

    /// Mint view receipts for database rows. Implementations may share access
    /// lookups; the default delegates to the single-entity authorization path.
    fn generate_database_row_view_access_receipts<'a>(
        &'a self,
        user_id: &'a MacroUserId<Lowercase<'_>>,
        row_ids: &'a [String],
    ) -> impl Future<
        Output = HashMap<String, Result<EntityAccessReceipt<ViewAccessLevel>, AccessError>>,
    > + Send
    + 'a {
        async move {
            let mut receipts = HashMap::with_capacity(row_ids.len());
            for row_id in row_ids {
                receipts.insert(
                    row_id.clone(),
                    self.generate_entity_access_receipt::<ViewAccessLevel>(
                        user_id,
                        None,
                        row_id,
                        EntityType::DatabaseRow,
                    )
                    .await,
                );
            }
            receipts
        }
    }

    /// Generates an [`EntityAccessReceipt<T>`] for an authenticated bot.
    ///
    /// User scope delegates to the acting user's permission path. Team scope
    /// resolves item, channel, foreign-entity, CRM, and owning-team permissions
    /// from the scoped team's shared pool plus explicit bot grants. Unsupported
    /// entity types return [`AccessError::BadRequest`].
    ///
    /// The type parameter `T` specifies the minimum permission required.
    /// Returns an error if the bot does not satisfy that requirement.
    fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        bot_id: BotId,
        scope: BotAccessScope,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<EntityAccessReceipt<T>, AccessError>> + Send;

    /// Get the access level a user has for an entity.
    ///
    /// Returns `None` if the user has no access to the entity.
    fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Option<AccessLevel>, AccessError>> + Send;

    /// Check if a user has at least the required access level for an entity.
    ///
    /// Returns the actual access level if access is granted.
    /// Returns an error if the user does not have sufficient access.
    fn check_access(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
        required_level: AccessLevel,
    ) -> impl Future<Output = Result<AccessLevel, AccessError>> + Send;

    /// Check if the public access level is at least the required access level for an entity.
    ///
    /// Returns the actual access level if access is granted.
    /// Returns an error if there is not sufficient access.
    fn check_public_access(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        required_level: AccessLevel,
    ) -> impl Future<Output = Result<AccessLevel, AccessError>> + Send;

    /// Get the user's permission for an entity.
    ///
    /// Returns `EntityPermission::AccessLevel` for items (documents, chats, projects, threads).
    /// Channels return `EntityPermission::ChannelRole` for active participants or
    /// `EntityPermission::ChannelViewOnly` for view-only access.
    ///
    /// Returns `AccessError::Unauthorized` if the user has no access.
    fn get_entity_permission(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
        user_org_id: Option<i64>,
    ) -> impl Future<Output = Result<EntityPermission, AccessError>> + Send;

    /// Get the user's permission for each of `entities`, in their order.
    ///
    /// Every result is what [`Self::get_entity_permission`] returns for that
    /// entity. Implementations may override this to share lookups across the
    /// batch. The default preserves correctness for test and alternate
    /// adapters by delegating to the single-entity API.
    fn get_entity_permissions<'a>(
        &'a self,
        user_id: &'a MacroUserId<Lowercase<'_>>,
        user_org_id: Option<i64>,
        entities: &'a [entity_kind::Entity<'_>],
    ) -> impl Future<Output = Vec<Result<EntityPermission, AccessError>>> + Send + 'a {
        async move {
            let mut permissions = Vec::with_capacity(entities.len());
            for entity in entities {
                permissions.push(
                    self.get_entity_permission(
                        Some(user_id),
                        &entity.entity_id,
                        entity.entity_type,
                        user_org_id,
                    )
                    .await,
                );
            }
            permissions
        }
    }

    /// Resolve a user's permission for a CRM company or contact **together
    /// with the entity's owning `team_id` and the user's role on that team**
    /// — all resolved from the same ownership lookup that grants access.
    /// Mint team-scoped CRM receipts off this rather than pairing
    /// [`Self::get_entity_permission`] with [`Self::get_user_team`], so the
    /// bundled team can't drift from the authorized entity for a multi-team
    /// user. The role rides along so CRM receipts can gate hidden-row
    /// visibility and governance actions on admin/owner without a second
    /// lookup. Errors `AccessError::Unauthorized` when access fails.
    ///
    /// No default impl on purpose: implementors must derive the team from the
    /// entity's ownership row (not the user's default team), so the invariant
    /// can't be silently weakened by inheriting a fallback.
    fn get_crm_entity_permission_with_team(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<(EntityPermission, Uuid, TeamRole), AccessError>> + Send;

    /// An import's receipt on a CRM pipeline, with the caller's team
    /// membership read in the same statement as the grant: the import
    /// classifies a refusal by that membership, so the two must not come
    /// from different snapshots. The receipt is decided as
    /// [`Self::generate_entity_access_receipt`] decides it.
    ///
    /// Only the database-backed service answers it; others fail loudly.
    fn generate_import_pipeline_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _pipeline_id: Uuid,
    ) -> impl Future<
        Output = Result<ImportAccess<Result<EntityAccessReceipt<T>, AccessError>>, AccessError>,
    > + Send {
        async {
            Err(AccessError::internal(
                "this access service does not check imports",
            ))
        }
    }

    /// An import's permission on a CRM company or contact, with its owning
    /// team and the caller's role (as
    /// [`Self::get_crm_entity_permission_with_team`]), beside the caller's
    /// team membership read in the same statement.
    ///
    /// Only the database-backed service answers it; others fail loudly.
    fn get_import_crm_entity_permission_with_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _entity_id: Uuid,
        _entity_type: EntityType,
    ) -> impl Future<
        Output = Result<ImportAccess<Result<CrmPermissionWithTeam, AccessError>>, AccessError>,
    > + Send {
        async {
            Err(AccessError::internal(
                "this access service does not check imports",
            ))
        }
    }

    /// The company each merged company's old id names now, for the ids a
    /// merge retired; see [`Self::current_entity_id`].
    fn merged_crm_company_ids(
        &self,
        _company_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, Uuid>, AccessError>> + Send {
        async { Ok(HashMap::new()) }
    }

    /// The contact each merged contact's old id names now, for the ids a
    /// merge retired; see [`Self::current_entity_id`].
    fn merged_crm_contact_ids(
        &self,
        _contact_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, Uuid>, AccessError>> + Send {
        async { Ok(HashMap::new()) }
    }

    /// What the company and contact ids among `entities` name now, in one
    /// lookup per kind; see [`Self::current_entity_id`]. Grants nothing.
    fn merged_crm_entity_ids(
        &self,
        entities: &[(EntityType, String)],
    ) -> impl Future<Output = Result<MergedCrmIds, AccessError>> + Send {
        async move {
            let mut merged = MergedCrmIds::default();
            for kind in [EntityType::CrmCompany, EntityType::CrmContact] {
                let ids: Vec<Uuid> = entities
                    .iter()
                    .filter(|(wanted, _)| *wanted == kind)
                    .filter_map(|(_, id)| id.parse().ok())
                    .collect();
                if ids.is_empty() {
                    continue;
                }
                let found = if kind == EntityType::CrmCompany {
                    self.merged_crm_company_ids(&ids).await?
                } else {
                    self.merged_crm_contact_ids(&ids).await?
                };
                for (retired, current) in found {
                    merged.insert(kind, retired, current);
                }
            }
            Ok(merged)
        }
    }

    /// Retired ids merged into the requested current records. Grants nothing;
    /// use [`Self::visible_crm_history_sources`] for a viewer's entity panel.
    fn merged_crm_history_ids(
        &self,
        _entities: &[(EntityType, String)],
    ) -> impl Future<Output = Result<MergedCrmIds, AccessError>> + Send {
        async { Ok(MergedCrmIds::default()) }
    }

    /// The id of the entity an id names now: for a company or contact merged
    /// away, the record it was merged into; for anything else, the id itself.
    ///
    /// Grants nothing. Every access check here is for exactly the id it is
    /// given, so a caller that accepts old ids resolves first, then
    /// authorizes, reads and writes the returned id only.
    fn current_entity_id(
        &self,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<String, AccessError>> + Send {
        async move {
            let Ok(record_id) = entity_id.parse::<Uuid>() else {
                return Ok(entity_id.to_owned());
            };
            let merged = match entity_type {
                EntityType::CrmCompany => self.merged_crm_company_ids(&[record_id]).await?,
                EntityType::CrmContact => self.merged_crm_contact_ids(&[record_id]).await?,
                _ => return Ok(entity_id.to_owned()),
            };
            Ok(merged
                .get(&record_id)
                .map_or_else(|| entity_id.to_owned(), Uuid::to_string))
        }
    }

    /// Get all user IDs that have access to a given entity.
    ///
    /// For Document, Chat, Project, and EmailThread: returns user IDs with direct
    /// access or inherited access through the project hierarchy via `entity_access`.
    /// For Channel: returns active channel participants.
    /// Returns `AccessError::BadRequest` for unsupported types (Team, User).
    ///
    /// The activity team feed applies this audience in SQL
    /// (`crates/search/feeds/activity/outbound/src/pg_activity_repo/team_feed.sql`), and
    /// [`Self::is_accessor`] and [`Self::get_users_by_entity_uncached`] answer
    /// the same audience, and [`EntityAudienceLookup`] resolves it for many
    /// entities at once (`outbound/pg_access_repo/queries/entity_audiences.rs`);
    /// keep them all in step.
    fn get_users_by_entity(
        &self,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// [`Self::get_users_by_entity`] without the adapter's per-process
    /// cache: grant and participant changes are visible to the next call.
    /// For callers that act on membership changes as they happen.
    ///
    /// The default delegates to [`Self::get_users_by_entity`], which is right
    /// for implementations that keep no cache.
    fn get_users_by_entity_uncached(
        &self,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send {
        self.get_users_by_entity(entity_id, entity_type)
    }

    /// Whether `principal_id` is in the set
    /// [`Self::get_users_by_entity_uncached`] returns for the entity, decided
    /// without listing every accessor and without any process cache.
    ///
    /// `principal_id` is a Macro user id (`macro|<email>`), matched as
    /// [`MacroUserIdStr`] lowercases it. Link-share access does not count.
    /// Unsupported entity types, malformed entity ids and malformed principal
    /// ids return [`AccessError::BadRequest`].
    ///
    /// The default tests membership in [`Self::get_users_by_entity_uncached`];
    /// the database-backed service overrides it with bounded lookups.
    fn is_accessor(
        &self,
        principal_id: &str,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send {
        async move {
            let Ok(principal) = MacroUserIdStr::parse_from_str(principal_id) else {
                return Err(AccessError::BadRequest("invalid principal_id"));
            };
            Ok(self
                .get_users_by_entity_uncached(entity_id, entity_type)
                .await?
                .iter()
                .any(|user| user.as_ref() == principal.as_ref()))
        }
    }

    /// The explicit accessors (as [`Self::get_users_by_entity_uncached`])
    /// whose access is at least `min_level`, such as a form's editors.
    ///
    /// The default asks each accessor's level; the database-backed service
    /// overrides it with one set-based read over the grants.
    fn get_users_by_entity_at_least(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        min_level: AccessLevel,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send {
        async move {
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

    /// Users eligible to see a call in Soup lists before a write changes access.
    /// Standalone calls require a direct grant. Channel and imported calls also
    /// admit their team and channel grants. Alternate services may use their
    /// entity audience.
    fn get_call_list_viewers(
        &self,
        call_id: &Uuid,
        _reach: CallListReach,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send {
        async move {
            self.get_users_by_entity(&call_id.to_string(), EntityType::Call)
                .await
        }
    }

    /// Resolve a call ID to its channel ID and share permission ID.
    ///
    /// Resolves the durable identity for native and imported calls.
    fn get_call_channel(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Option<CallChannelInfo>, AccessError>> + Send;

    /// Resolve a channel ID to the call's channel info and share permission ID.
    ///
    /// Checks both `calls` (active) and `call_records` (archived) tables.
    fn get_call_channel_by_channel_id(
        &self,
        channel_id: &Uuid,
    ) -> impl Future<Output = Result<Option<CallChannelInfo>, AccessError>> + Send;

    /// Look up the team a user belongs to and the role they hold in it.
    ///
    /// Returns `None` if the user has no team membership.
    fn get_user_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Option<UserTeamInfo>, AccessError>> + Send;
}

/// Enumerates the databases a user can reach. Kept apart from
/// [`EntityAccessService`], which answers for one entity at a time: only the
/// databases catalog needs every grant at once.
pub trait AccessibleDatabases: Clone + Send + Sync + 'static {
    /// The highest access level the user has on every database they can
    /// reach, ordered by database id. Trashed databases are still listed.
    fn accessible_databases(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<(Uuid, AccessLevel)>, AccessError>> + Send;
}

/// Enumerates the forms a user can reach through grants. Kept apart from
/// [`EntityAccessService`], which answers for one entity at a time: only the
/// forms catalog needs every grant at once.
pub trait AccessibleForms: Clone + Send + Sync + 'static {
    /// The highest access level the user's grants hold on every live form,
    /// ordered by form id. Public forms the user holds no grant on are not
    /// listed, and neither are trashed forms.
    fn accessible_forms(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<(Uuid, AccessLevel)>, AccessError>> + Send;
}

/// No-op [`EntityAccessService`] for binaries that need to satisfy the
/// bound but never check access — e.g. schema-only GraphQL SDL export.
/// `get_user_team` reports no membership; every other method errors.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoOpEntityAccessService;

impl EntityAccessService for NoOpEntityAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn is_accessor(
        &self,
        _principal_id: &str,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<bool, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_users_by_entity_uncached(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Err(AccessError::internal(
            "entity access service not configured",
        ))
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(None)
    }
}

/// Directory of pipeline grants for CRM navigation.
pub trait AccessiblePipelines: Clone + Send + Sync + 'static {
    /// Highest effective grant on each accessible pipeline.
    fn accessible_pipelines(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<(Uuid, AccessLevel)>, AccessError>> + Send;
    /// Highest effective grant on each of `ids` the user can access, without
    /// reading their other pipelines.
    fn pipelines_access(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, AccessLevel>, AccessError>> + Send;
}

/// Which teams hold access to an entity as a team.
///
/// A team holds access when the entity is granted to the team itself, not
/// when one of its members can open it: a `team` grant, a grant to a channel
/// the team owns, membership of a team channel for that channel (and its
/// calls), or a CRM record the team owns that some member may see. Link
/// shares never count. CRM records are not visible to every member, so a
/// caller acting for one member checks [`Self::get_team_crm_viewers`] too. Team-workspace webhooks match entity events through it
/// (`crates/platform/events/event_access/ACCESS_MODEL.md`, "Team webhooks").
pub trait EntityTeamAccess: Clone + Send + Sync + 'static {
    /// The teams holding access to the entity, sorted and deduplicated, read
    /// through to the database. With `min_level`, only grants at or above it
    /// count; channels and CRM records carry no team-level grant, so they
    /// reach no team under a floor. Unsupported entity types and malformed
    /// ids return [`AccessError::BadRequest`].
    fn get_teams_by_entity(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        min_level: Option<AccessLevel>,
    ) -> impl Future<Output = Result<Vec<Uuid>, AccessError>> + Send;

    /// Of `users`, those who may see a CRM company, contact or pipeline as
    /// members of `team_id` (CRM access, and admins only for a hidden
    /// record), read through to the database. Every other entity type
    /// returns no one: only CRM records hide from some of a team that holds
    /// them.
    fn get_team_crm_viewers(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        team_id: Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;
}

/// Resolves the current users of many entities of one type at once.
pub trait EntityAudienceLookup: Clone + Send + Sync + 'static {
    /// Returns the users with current access to each of `entity_ids`, grouping
    /// entities whose users are the same.
    ///
    /// Each entity's users are those [`EntityAccessService::get_users_by_entity`]
    /// returns for it, and for an initiative also the owner's team while its
    /// link share is `TEAM`, as Soup lists it. Entities without users may be left out, and so are ids of
    /// grant-based kinds that are not UUIDs, which can hold no grant, instead of
    /// failing the rest. Returned ids are spelled as they were passed in, every
    /// spelling of one entity included.
    fn get_entity_audiences(
        &self,
        entity_type: EntityType,
        entity_ids: &[&str],
    ) -> impl Future<Output = Result<Vec<EntityAudience>, AccessError>> + Send;

    /// Returns the active members of the channel `channel_id`, read now: the
    /// audiences above may come from a cache a few seconds old, which misses a
    /// membership change the caller is reacting to.
    fn get_current_channel_users(
        &self,
        channel_id: &str,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;

    /// Returns the users [`EntityAccessService::get_users_by_entity`] returns
    /// for one entity, read now rather than from its cache: a caller comparing
    /// the audience before and after its own write, or checking who can still
    /// see an entity after an access change, must not see the earlier answer.
    /// A channel answers with its active members, and an initiative adds its
    /// `TEAM` link audience as above. Kinds outside the grant
    /// audience (calls, email threads, ...) may still answer from a cache.
    fn get_current_entity_users(
        &self,
        entity_type: EntityType,
        entity_id: &str,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;
}

/// Reads the ids a user's entity access derives from: the user, their teams
/// and the channels they take part in. Queries that widen to everything a
/// user can reach (project-scoped email, search) filter on these.
///
/// Object-safe, so adapters that need it hold an `Arc<dyn UserSourceIds>`
/// and the composition root picks the implementation.
pub trait UserSourceIds: Send + Sync + 'static {
    /// The source ids for `user_id`.
    fn user_source_ids<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'a>,
    ) -> futures::future::BoxFuture<'a, Result<Vec<String>, rootcause::Report>>;
}

/// Resolves viewer-relative share provenance for a bounded batch of entities.
pub trait EntityShareProvenanceLookup: Clone + Send + Sync + 'static {
    /// Resolve how each requested entity reached `user_id`: by name, in a direct
    /// message, in a channel, or through a team, the most direct grant first.
    /// Entities the viewer holds no grant on are omitted. Rejects batches exceeding
    /// [`crate::models::MAX_SHARE_PROVENANCE_ENTITIES`].
    fn get_entities_share_provenance(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entities: &[(Uuid, EntityType)],
    ) -> impl Future<Output = Result<Vec<EntityShareProvenance>, AccessError>> + Send;
}

/// Lists the people outside an editor's team who can already open an entity,
/// so they can be offered as its assignees.
pub trait OutsideTeamPeopleLookup: Clone + Send + Sync + 'static {
    /// The people outside the receipt's user's team who can open its entity,
    /// as [`AccessRepository::get_outside_team_people`] lists them, at most
    /// [`crate::models::MAX_OUTSIDE_TEAM_PEOPLE`]. Only tasks and
    /// projects (documents and initiatives) answer; other kinds are a bad
    /// request, and a receipt without a signed-in user is unauthorized.
    fn get_outside_team_people(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, AccessError>> + Send;
}
