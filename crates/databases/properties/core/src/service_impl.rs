//! Service implementation for properties.

mod activity_visibility;
mod agent_assignees;
mod crm_references;
mod helpers;
mod options;
mod start_and_due;
mod task_properties;
mod visibility;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use activity_core::Actor;
use bot_id::BotIdStr;
use document_sub_type::DocumentSubType;
use entity_access_core::models::{
    BotReceiptScope, EntityAccessAuth, EntityAccessReceipt, EntityType as AccessEntityType,
    RequiredPermission,
};
use macro_event_broker_core::{MacroEventBroker, NoopMacroEventBroker};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::api::requests::SetPropertyValue;
use properties_types::api::{
    AddPropertyOptionRequest, CreatePropertyDefinitionRequest, CreatePropertyScope,
    PropertyDataType, UpdatePropertyOptionRequest, is_valid_hex_color,
};
use properties_types::convert_set_property_value_to_property_value;
use properties_types::service::entity_property::EntityProperty;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use properties_types::service::property_change_source::PropertyChangeSource;
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions;
use properties_types::service::property_option::{PropertyOption, PropertyOptionValue};
use properties_types::service::property_value::PropertyValue;
use properties_types::{DataType, PropertyOwner};
use properties_types::{EntityReference, EntityType};
use system_properties_core::legacy_status_write::{
    LegacyStatusCaller, is_system_status_option, legacy_status_write_span,
};
use system_properties_core::model::{StatusOption, SystemPropertyKey};
use tracing::Instrument;
use uuid::Uuid;

use super::error::{InvalidStoredPropertyValue, PropertiesErr};
use super::events::{
    EntityPropertiesClearedMetadata, EntityPropertyDeletedMetadata, EntityPropertyUpdatedMetadata,
    PropertyCreatedMetadata, PropertyDeletedMetadata, PropertyMacroEvent,
    PropertyOptionCreatedMetadata, PropertyOptionDeletedMetadata, PropertyOptionUpdatedMetadata,
};
use super::metadata;
use super::model::{
    CreatePropertyDefinitionOutcome, CreatePropertyOptionWithIdOutcome, EditReceipt,
    EntityOptionUpdateOutcome, EntityPropertyInfo, EntityPropertyMutationSnapshot,
    EntityPropertyOptionSelection, EntityPropertyOptionUpdate, PropertyAccessReceiptExt,
    PropertyDefinitionOwner, PropertyOptionReplaceOutcome, PropertyOptionReplacePlan,
    PropertyTargetKey, ResolvedPropertySubject, TagPromotionOutcome, TagScope, TagSet,
    UpdatePropertyOptionOutcome, ViewReceipt,
};
use super::ports::{
    AgentAssignees, InitiativeAssigneeService, NotificationService, PermissionService,
    PropertiesRepo,
};
use super::service::{PropertiesService, TeamReceipt, team_id_from_receipt};

use helpers::{
    extract_option_ids_from_property_value, is_company_deal_definition,
    is_system_company_deal_field, reject_company_deal_field, reject_derived_property,
};
pub use helpers::{is_company_deal_property, is_property_applicable_to};
use visibility::definition_viewer;

// Database cells must commit with their table version and change journal.
fn require_generic_property_target(entity_type: AccessEntityType) -> Result<(), PropertiesErr> {
    if entity_type == AccessEntityType::DatabaseRow {
        return Err(PropertiesErr::Validation(
            "Database row properties must be edited through database operations".into(),
        ));
    }
    Ok(())
}

struct PublishedEventActors {
    actor: Option<Actor<'static>>,
    on_behalf_of: Option<MacroUserIdStr<'static>>,
    actor_user_id: Option<MacroUserIdStr<'static>>,
}

fn published_event_actors<T: RequiredPermission>(
    access: &EntityAccessReceipt<T>,
) -> PublishedEventActors {
    match access.auth() {
        EntityAccessAuth::Authenticated(user) => PublishedEventActors {
            actor: None,
            on_behalf_of: None,
            actor_user_id: Some(user.clone()),
        },
        EntityAccessAuth::Bot(bot) => match bot.scope() {
            BotReceiptScope::User { acting_user } => PublishedEventActors {
                actor: Some(Actor::new_from_bot(bot.bot_id())),
                on_behalf_of: Some(acting_user.clone()),
                actor_user_id: None,
            },
            BotReceiptScope::Team { .. } => PublishedEventActors {
                actor: Some(Actor::new_from_bot(bot.bot_id())),
                on_behalf_of: None,
                actor_user_id: None,
            },
            BotReceiptScope::Channel { .. } => PublishedEventActors {
                actor: None,
                on_behalf_of: None,
                actor_user_id: None,
            },
        },
        EntityAccessAuth::Unauthenticated | EntityAccessAuth::Internal => PublishedEventActors {
            actor: None,
            on_behalf_of: None,
            actor_user_id: None,
        },
    }
}

fn inheritance_error(error: PropertiesErr) -> PropertiesErr {
    match error {
        PropertiesErr::Repo(error) if error.is::<InvalidStoredPropertyValue>() => {
            PropertiesErr::Validation("Stored assignees are invalid".to_string())
        }
        error => error,
    }
}

/// Implementation of [`PropertiesService`] using repository, permission,
/// notification, and event-publishing ports.
#[derive(Debug)]
pub struct PropertiesServiceImpl<R, P, N, B = NoopMacroEventBroker>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
{
    repository: R,
    permission_service: Option<P>,
    notification_service: Option<N>,
    event_broker: B,
    initiative_assignees: Option<Arc<dyn InitiativeAssigneeService>>,
    agent_assignees: Option<Arc<dyn AgentAssignees>>,
}

impl<R, P, N> PropertiesServiceImpl<R, P, N>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
{
    /// Create a new PropertiesService with optional permission service and notification service.
    pub fn new(
        repository: R,
        permission_service: Option<P>,
        notification_service: Option<N>,
    ) -> Self {
        Self {
            repository,
            permission_service,
            notification_service,
            event_broker: NoopMacroEventBroker,
            initiative_assignees: None,
            agent_assignees: None,
        }
    }
}

impl<R, P, N, B> PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
{
    /// Replace the event broker while preserving every other service dependency.
    pub fn with_event_broker<B2: MacroEventBroker>(
        self,
        event_broker: B2,
    ) -> PropertiesServiceImpl<R, P, N, B2> {
        PropertiesServiceImpl {
            repository: self.repository,
            permission_service: self.permission_service,
            notification_service: self.notification_service,
            event_broker,
            initiative_assignees: self.initiative_assignees,
            agent_assignees: self.agent_assignees,
        }
    }

    /// Supply the initiative domain's assignee-sharing capability.
    pub fn with_initiative_assignees(
        mut self,
        initiative_assignees: Arc<dyn InitiativeAssigneeService>,
    ) -> Self {
        self.initiative_assignees = Some(initiative_assignees);
        self
    }

    /// Supply the bots domain's agent facts, which an Assignees write that
    /// adds an agent needs to check the writer may assign it.
    pub fn with_agent_assignees(mut self, agent_assignees: Arc<dyn AgentAssignees>) -> Self {
        self.agent_assignees = Some(agent_assignees);
        self
    }

    /// Publish a property lifecycle event without coupling broker availability
    /// to a completed mutation.
    fn publish_property_event(&self, event: PropertyMacroEvent) {
        drop(self.event_broker.send_event(&event).inspect_err(|error| {
            tracing::error!(error = ?error, "failed to schedule property event");
        }));
    }

    /// Build a creation event from the authoritative persisted definition.
    fn property_created_event(
        property: &PropertyDefinition,
        actor_user_id: &MacroUserIdStr<'_>,
    ) -> PropertyMacroEvent {
        PropertyMacroEvent::created(PropertyCreatedMetadata {
            property_definition_id: property.id,
            actor_user_id: Some(actor_user_id.clone().into_owned()),
            owner: property.owner.clone(),
            display_name: property.display_name.clone(),
            data_type: property.data_type,
            is_multi_select: property.is_multi_select,
            specific_entity_type: property.specific_entity_type,
            created_at: property.created_at,
        })
    }

    /// Build an option creation event from the authoritative persisted state.
    fn property_option_created_event(
        option: &PropertyOption,
        owner: &PropertyOwner,
        actor_user_id: &MacroUserIdStr<'_>,
    ) -> PropertyMacroEvent {
        PropertyMacroEvent::property_option_created(PropertyOptionCreatedMetadata {
            option_id: option.id,
            property_definition_id: option.property_definition_id,
            owner: Some(owner.clone()),
            actor_user_id: Some(actor_user_id.clone().into_owned()),
            value: option.value.clone(),
            color: option.color.clone(),
            display_order: option.display_order,
        })
    }

    /// Build an option update event from the authoritative post-update state.
    fn property_option_updated_event(
        option: &PropertyOption,
        owner: &PropertyOwner,
        actor_user_id: &MacroUserIdStr<'_>,
    ) -> PropertyMacroEvent {
        PropertyMacroEvent::property_option_updated(PropertyOptionUpdatedMetadata {
            option_id: option.id,
            property_definition_id: option.property_definition_id,
            owner: Some(owner.clone()),
            actor_user_id: Some(actor_user_id.clone().into_owned()),
            value: option.value.clone(),
            color: option.color.clone(),
            display_order: option.display_order,
        })
    }

    /// Build an option deletion event from the value captured before deletion.
    fn property_option_deleted_event(
        option: &PropertyOption,
        owner: &PropertyOwner,
        actor_user_id: &MacroUserIdStr<'_>,
    ) -> PropertyMacroEvent {
        PropertyMacroEvent::property_option_deleted(PropertyOptionDeletedMetadata {
            option_id: option.id,
            property_definition_id: option.property_definition_id,
            owner: Some(owner.clone()),
            actor_user_id: Some(actor_user_id.clone().into_owned()),
            value: option.value.clone(),
        })
    }

    /// Build an entity-property update event from committed persistence state.
    fn entity_property_updated_event<T: RequiredPermission>(
        property: &EntityProperty,
        value: &Option<PropertyValue>,
        previous_value: &Option<PropertyValue>,
        access: &EntityAccessReceipt<T>,
        source: Option<&PropertyChangeSource>,
        inherited_from_project: Option<Uuid>,
    ) -> PropertyMacroEvent {
        let PublishedEventActors {
            actor,
            on_behalf_of,
            actor_user_id,
        } = published_event_actors(access);
        PropertyMacroEvent::entity_property_updated(EntityPropertyUpdatedMetadata {
            entity_property_id: property.id,
            entity_id: property.entity_id.clone(),
            entity_type: property.entity_type,
            property_definition_id: property.property_definition_id,
            actor_user_id,
            actor,
            on_behalf_of,
            source: source.cloned(),
            inherited_from_project,
            value: value.clone(),
            previous_value: previous_value.clone(),
            updated_at: property.updated_at,
        })
    }

    /// Publish each authoritative mutation returned by a bulk transaction.
    fn publish_entity_property_selection_events(
        &self,
        selections: &[EntityPropertyOptionSelection],
        access: &EditReceipt,
    ) {
        for mutation in selections
            .iter()
            .filter_map(|selection| selection.mutation.as_ref())
        {
            self.publish_property_event(Self::entity_property_updated_event(
                &mutation.property,
                &mutation.value,
                &mutation.previous_value,
                access,
                None,
                None,
            ));
        }
    }

    /// The permission service, or the error every receipt-minting path maps a
    /// missing one to.
    fn permission_service(&self) -> Result<&P, PropertiesErr> {
        self.permission_service
            .as_ref()
            .ok_or(PropertiesErr::PermissionServiceNotConfigured)
    }

    /// Resolve canonical access receipts to internal properties storage keys.
    async fn resolve_subjects<T: RequiredPermission>(
        &self,
        access: &[EntityAccessReceipt<T>],
    ) -> Result<Vec<ResolvedPropertySubject>, PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        let document_ids = access
            .iter()
            .filter(|receipt| receipt.entity_type() == AccessEntityType::Document)
            .filter_map(|receipt| Uuid::parse_str(receipt.entity_id()).ok())
            .collect::<HashSet<_>>();

        let document_sub_types = if document_ids.is_empty() {
            HashMap::new()
        } else {
            self.repository
                .get_document_sub_types(&document_ids.into_iter().collect::<Vec<_>>())
                .await
                .map_err(anyhow::Error::from)?
        };

        access
            .iter()
            .map(|receipt| {
                let canonical_entity_type = receipt.entity_type();
                let storage_entity_type = match canonical_entity_type {
                    AccessEntityType::Document => Uuid::parse_str(receipt.entity_id())
                        .ok()
                        .and_then(|document_id| document_sub_types.get(&document_id))
                        .map_or(EntityType::Document, |sub_type| match sub_type {
                            DocumentSubType::Task => EntityType::Task,
                            DocumentSubType::Snippet
                            | DocumentSubType::Skill
                            | DocumentSubType::InitiativeDescription => EntityType::Document,
                        }),
                    other => super::model::storage_entity_type(other).ok_or_else(|| {
                        PropertiesErr::Validation(format!(
                            "Unsupported property target type: {other}"
                        ))
                    })?,
                };

                Ok(ResolvedPropertySubject {
                    canonical_key: PropertyTargetKey {
                        entity_id: receipt.entity_id().to_string(),
                        entity_type: canonical_entity_type,
                    },
                    storage_entity_type,
                })
            })
            .collect()
    }

    /// Check definition visibility before removing values. Legacy company
    /// deal fields remain frozen, while removals on other entity kinds stay allowed.
    async fn check_value_removal(
        &self,
        auth: &EntityAccessAuth,
        property_definition_id: Uuid,
        entity_type: EntityType,
    ) -> Result<(), PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        if entity_type != EntityType::Company
            && (matches!(auth, EntityAccessAuth::Internal)
                || SystemPropertyKey::is_system_uuid(property_definition_id))
        {
            return Ok(());
        }
        match self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
        {
            Some(definition) => {
                if entity_type == EntityType::Company {
                    reject_company_deal_field(&definition)?;
                }
                self.require_definition_access(auth, &definition).await
            }
            None => Err(PropertiesErr::NotFound),
        }
    }

    /// Resolve one canonical access receipt to its internal storage key.
    async fn resolve_subject<T: RequiredPermission>(
        &self,
        access: &EntityAccessReceipt<T>,
    ) -> Result<ResolvedPropertySubject, PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        self.resolve_subjects(std::slice::from_ref(access))
            .await?
            .pop()
            .ok_or_else(|| PropertiesErr::Validation("Missing property target".to_string()))
    }

    /// Fetch a property definition, ensuring it exists, isn't a system
    /// property, and is owned by the caller (their user property or a property
    /// of their team).
    async fn owned_modifiable_definition(
        &self,
        property_definition_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team_id: Option<Uuid>,
    ) -> Result<PropertyDefinition, PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        let property = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::NotFound)?;

        if property.is_system {
            return Err(PropertiesErr::SystemPropertyNotModifiable);
        }

        self.repository
            .get_property_definition_with_owner(property_definition_id, user_id, team_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::NotFound)
    }

    /// Why an option delete found nothing under the definition it named:
    /// [`PropertiesErr::OptionInAnotherDefinition`] when `found` lives on
    /// under another definition the caller can read (its own, its team's or a
    /// built-in one, as `get_property_options` decides;
    /// a promoted tag keeps its id), which a delete sent again after a lost
    /// reply must not take for its own deletion; otherwise `gone`, so a
    /// caller learns nothing of options it cannot see.
    async fn elsewhere_or(
        &self,
        found: Option<PropertyOption>,
        user_id: &MacroUserIdStr<'_>,
        team_id: Option<Uuid>,
        gone: PropertiesErr,
    ) -> Result<PropertiesErr, PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        let Some(option) = found else {
            return Ok(gone);
        };
        let owned = self
            .repository
            .get_property_definition_with_owner(option.property_definition_id, user_id, team_id)
            .await
            .map_err(anyhow::Error::from)?
            .is_some();
        // The owner lookup leaves out built-in definitions, which every caller reads.
        let visible = owned
            || self
                .repository
                .get_property_definition(option.property_definition_id)
                .await
                .map_err(anyhow::Error::from)?
                .is_some_and(|definition| definition.is_system);
        Ok(if visible {
            PropertiesErr::OptionInAnotherDefinition
        } else {
            gone
        })
    }

    /// [`Self::elsewhere_or`] for an option read again now.
    async fn missing_option(
        &self,
        option_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team_id: Option<Uuid>,
        gone: PropertiesErr,
    ) -> Result<PropertiesErr, PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        let found = self
            .repository
            .get_property_option(option_id)
            .await
            .map_err(anyhow::Error::from)?;
        self.elsewhere_or(found, user_id, team_id, gone).await
    }

    /// Resolve the personal tag definition that owns `option_id`, rejecting
    /// options the caller does not own and options that are not labels.
    async fn owned_personal_tag_option(
        &self,
        option_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<(PropertyOption, PropertyDefinition), PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        let option = self
            .repository
            .get_property_option(option_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::OptionNotFound)?;

        let definition = self
            .repository
            .get_tag_definition(PropertyDefinitionOwner::User(user_id))
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::OptionNotFound)?;

        if option.property_definition_id != definition.id {
            return Err(PropertiesErr::OptionNotFound);
        }

        Ok((option, definition))
    }

    /// Provision the team tag set the caller is sharing a label into.
    async fn target_team_tag_definition(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> Result<PropertyDefinition, PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        let team_id = team_id_from_receipt(team).ok_or(PropertiesErr::TeamMembershipRequired)?;
        let result = self
            .repository
            .get_or_create_tag_definition(PropertyDefinitionOwner::Team(team_id))
            .await
            .map_err(anyhow::Error::from)?;

        if result.created {
            self.publish_property_event(Self::property_created_event(&result.definition, user_id));
        }

        Ok(result.definition)
    }

    /// Publish one entity-property event per entity an option delete or tag
    /// remap rewrote, so search, activity and Soup rebuild those entities from
    /// the committed rows.
    fn publish_option_change_events(
        &self,
        mutations: &[EntityPropertyMutationSnapshot],
        actor: &MacroUserIdStr<'_>,
    ) {
        for mutation in mutations {
            self.publish_property_event(PropertyMacroEvent::entity_property_updated(
                EntityPropertyUpdatedMetadata {
                    inherited_from_project: None,
                    entity_property_id: mutation.property.id,
                    entity_id: mutation.property.entity_id.clone(),
                    entity_type: mutation.property.entity_type,
                    property_definition_id: mutation.property.property_definition_id,
                    actor_user_id: Some(actor.clone().into_owned()),
                    actor: None,
                    on_behalf_of: None,
                    source: None,
                    value: mutation.value.clone(),
                    previous_value: mutation.previous_value.clone(),
                    updated_at: mutation.property.updated_at,
                },
            ));
        }
    }

    /// Resolve a tag set's options. A missing definition yields an empty set.
    async fn build_tag_set(
        &self,
        scope: TagScope,
        definition: Option<PropertyDefinition>,
    ) -> Result<TagSet, PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        match definition {
            Some(definition) => {
                let options = self
                    .repository
                    .get_property_options(definition.id)
                    .await
                    .map_err(anyhow::Error::from)?;
                Ok(TagSet {
                    scope,
                    definition: Some(definition),
                    options,
                })
            }
            None => Ok(TagSet {
                scope,
                definition: None,
                options: Vec::new(),
            }),
        }
    }

    /// Validate that the given option IDs exist for the property definition.
    /// Returns an error if any option ID is invalid.
    pub async fn validate_property_options(
        &self,
        property_definition_id: Uuid,
        option_ids: &[Uuid],
    ) -> Result<(), PropertiesErr>
    where
        anyhow::Error: From<R::Err>,
    {
        if option_ids.is_empty() {
            return Ok(());
        }

        tracing::debug!(
            property_definition_id = %property_definition_id,
            option_ids = ?option_ids,
            "validating property options"
        );

        let valid_count = self
            .repository
            .count_valid_property_options(property_definition_id, option_ids)
            .await
            .map_err(anyhow::Error::from)?;

        if valid_count != option_ids.len() as i64 {
            return Err(PropertiesErr::Validation(format!(
                "Invalid property options: {} provided but only {} valid for property {}",
                option_ids.len(),
                valid_count,
                property_definition_id
            )));
        }

        Ok(())
    }
}

impl<R, P, N, B> PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
    anyhow::Error: From<R::Err>,
{
    /// The deprecated legacy write: the task catalog's option for a system
    /// Status option, counted by caller kind.
    async fn legacy_status_option(
        &self,
        access: &EditReceipt,
        source: Option<&PropertyChangeSource>,
        option_id: Uuid,
    ) -> Result<PropertyOption, PropertiesErr> {
        Ok(self
            .repository
            .task_catalog_status_option(access.entity_id(), option_id)
            .instrument(legacy_status_write_span(legacy_status_caller(
                access, source,
            )))
            .await
            .map_err(anyhow::Error::from)?)
    }
}

/// Who sent a legacy Status write, for its counter.
fn legacy_status_caller(
    access: &EditReceipt,
    source: Option<&PropertyChangeSource>,
) -> LegacyStatusCaller {
    match (source, access.auth()) {
        (Some(PropertyChangeSource::GithubPullRequest { .. }), _) => {
            LegacyStatusCaller::Integration
        }
        (None, EntityAccessAuth::Bot(_)) => LegacyStatusCaller::Agent,
        (None, EntityAccessAuth::Internal) => LegacyStatusCaller::Internal,
        (None, EntityAccessAuth::Authenticated(_) | EntityAccessAuth::Unauthenticated) => {
            LegacyStatusCaller::User
        }
    }
}

impl<R, P, N, B> PropertiesService for PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
    anyhow::Error: From<R::Err> + From<P::Err> + From<N::Err>,
{
    #[tracing::instrument(skip(self, access), fields(entity_id = %access.entity_id(), entity_type = ?access.entity_type()), err)]
    async fn get_entity_properties(
        &self,
        access: &ViewReceipt,
    ) -> Result<Vec<EntityPropertyInfo>, PropertiesErr> {
        // Tag properties are filtered in the query to definitions the viewer
        // can see: their own and their teams'. Receipts without an
        // authenticated user (anonymous public / internal) see no tags.
        let subject = self.resolve_subject(access).await?;
        let tag_viewer_user_id = access
            .authenticated_user()
            .map(|user| user.as_ref())
            .unwrap_or_default();
        let mut properties = self
            .repository
            .get_entity_properties(
                access.entity_id(),
                subject.storage_entity_type,
                tag_viewer_user_id,
            )
            .await
            .map_err(anyhow::Error::from)?;
        let visible = self
            .visible_definition_ids(
                access.auth(),
                &properties
                    .iter()
                    .map(|property| (property.property_definition_id, &property.owner))
                    .collect::<Vec<_>>(),
            )
            .await?;
        let hide_company_deals = access.entity_type() == AccessEntityType::CrmCompany;
        properties.retain(|property| {
            visible.contains(&property.property_definition_id)
                && !(hide_company_deals
                    && is_company_deal_definition(
                        property.property_definition_id,
                        &property.owner,
                        &property.display_name,
                        property.data_type,
                        property.is_multi_select,
                    ))
        });
        Ok(properties)
    }

    #[tracing::instrument(skip(self, user_id), err)]
    async fn list_caller_tag_sets(
        &self,
        user_id: &str,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, PropertiesErr> {
        Ok(self
            .repository
            .get_caller_tag_definitions(user_id)
            .await
            .map_err(anyhow::Error::from)?)
    }

    #[tracing::instrument(skip(self, access), fields(entity_id = %access.entity_id(), entity_type = ?access.entity_type(), property_definition_id = %property_definition_id))]
    async fn get_property_value(
        &self,
        access: &ViewReceipt,
        property_definition_id: Uuid,
    ) -> Result<Option<PropertyValue>, PropertiesErr> {
        if access.entity_type() == AccessEntityType::CrmCompany {
            if is_system_company_deal_field(property_definition_id) {
                return Ok(None);
            }
            if !SystemPropertyKey::is_system_uuid(property_definition_id) {
                let Some(definition) = self
                    .repository
                    .get_property_definition(property_definition_id)
                    .await
                    .map_err(anyhow::Error::from)?
                else {
                    return Ok(None);
                };
                if is_company_deal_property(&definition) {
                    return Ok(None);
                }
                if !matches!(access.auth(), EntityAccessAuth::Internal) {
                    match self
                        .require_definition_access(access.auth(), &definition)
                        .await
                    {
                        Ok(()) => {}
                        Err(PropertiesErr::NotFound) => return Ok(None),
                        Err(error) => return Err(error),
                    }
                }
            }
        } else {
            match self
                .require_definition_id_access(access.auth(), property_definition_id)
                .await
            {
                Ok(()) => {}
                Err(PropertiesErr::NotFound) => return Ok(None),
                Err(error) => return Err(error),
            }
        }
        let subject = self.resolve_subject(access).await?;
        Ok(self
            .repository
            .get_entity_property_value(
                access.entity_id(),
                subject.storage_entity_type,
                property_definition_id,
            )
            .await
            .map_err(anyhow::Error::from)?)
    }

    #[tracing::instrument(skip(self, access, property_ids), fields(entity_id = %access.entity_id(), entity_type = ?access.entity_type(), property_count = property_ids.len()), err)]
    async fn get_property_values(
        &self,
        access: &ViewReceipt,
        property_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, PropertyValue>, PropertiesErr> {
        let hide_company_deals = access.entity_type() == AccessEntityType::CrmCompany;
        let mut property_ids: Vec<Uuid> = property_ids
            .iter()
            .copied()
            .filter(|id| !(hide_company_deals && is_system_company_deal_field(*id)))
            .collect();
        if property_ids.is_empty() {
            return Ok(HashMap::new());
        }

        let is_internal = matches!(access.auth(), EntityAccessAuth::Internal);
        let needs_definitions = !is_internal
            || (hide_company_deals
                && property_ids
                    .iter()
                    .any(|id| !SystemPropertyKey::is_system_uuid(*id)));
        if needs_definitions {
            let definitions = self
                .repository
                .get_property_definitions(&property_ids)
                .await
                .map_err(anyhow::Error::from)?;
            let hidden_deals: HashSet<Uuid> = if hide_company_deals {
                definitions
                    .iter()
                    .filter(|definition| is_company_deal_property(definition))
                    .map(|definition| definition.id)
                    .collect()
            } else {
                HashSet::new()
            };
            if is_internal {
                property_ids.retain(|id| !hidden_deals.contains(id));
            } else {
                let visible = self
                    .visible_definition_ids(
                        access.auth(),
                        &definitions
                            .iter()
                            .map(|property| (property.id, &property.owner))
                            .collect::<Vec<_>>(),
                    )
                    .await?;
                property_ids.retain(|id| visible.contains(id) && !hidden_deals.contains(id));
            }
            if property_ids.is_empty() {
                return Ok(HashMap::new());
            }
        }

        let subject = self.resolve_subject(access).await?;
        Ok(self
            .repository
            .get_entity_property_values(
                access.entity_id(),
                subject.storage_entity_type,
                &property_ids,
            )
            .await
            .map_err(anyhow::Error::from)?)
    }

    #[tracing::instrument(skip(self, access), fields(entity_id = %access.entity_id(), entity_type = ?access.entity_type(), property_key = ?property_key))]
    async fn get_system_property_value(
        &self,
        access: &ViewReceipt,
        property_key: SystemPropertyKey,
    ) -> Result<Option<PropertyValue>, PropertiesErr> {
        self.get_property_value(access, property_key.uuid()).await
    }

    async fn set_entity_property(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> Result<EntityPropertyWithDefinition, PropertiesErr> {
        self.set_entity_property_with_source(access, property_definition_id, value, None)
            .await
    }

    async fn catalog_status_option_by_name(
        &self,
        access: &EditReceipt,
        source: Option<&PropertyChangeSource>,
        name: &str,
    ) -> Result<Uuid, PropertiesErr> {
        self.repository
            .task_catalog_status_option_by_name(access.entity_id(), name)
            .instrument(legacy_status_write_span(legacy_status_caller(
                access, source,
            )))
            .await
            .map_err(anyhow::Error::from)?
            .map(|option| option.id)
            .ok_or_else(|| PropertiesErr::Validation(format!("unknown status: {name}")))
    }

    // The value is never recorded: a user reference carries a user id,
    // which is an email.
    #[tracing::instrument(
        skip(self, access, value, source),
        fields(
            entity_id = %access.entity_id(),
            entity_type = ?access.entity_type(),
            property_definition_id = %property_definition_id,
            has_value = value.is_some(),
            has_source = source.is_some()
        )
    )]
    async fn set_entity_property_with_source(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
        source: Option<PropertyChangeSource>,
    ) -> Result<EntityPropertyWithDefinition, PropertiesErr> {
        Ok(self
            .set_entity_property_with_effects(access, property_definition_id, value, source)
            .await?
            .property)
    }

    #[tracing::instrument(skip_all, fields(task_id = %access.entity_id(), has_value = value.is_some()), err)]
    async fn set_task_blocking_with_effects(
        &self,
        access: &ViewReceipt,
        value: Option<SetPropertyValue>,
        source: Option<PropertyChangeSource>,
    ) -> Result<super::model::EntityPropertyMutation, PropertiesErr> {
        let subject = self.resolve_subject(access).await?;
        if subject.storage_entity_type != EntityType::Task {
            return Err(PropertiesErr::Validation(
                "Blocking must target a task".into(),
            ));
        }
        let definition = self
            .repository
            .get_property_definition(SystemPropertyKey::BLOCKING_UUID)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or_else(|| {
                PropertiesErr::Validation("Blocking property definition not found".into())
            })?;
        if let Some(value) = &value {
            value
                .validate_compatibility(&definition.data_type, definition.is_multi_select)
                .map_err(|error| PropertiesErr::Validation(error.to_string()))?;
        }
        let change = self
            .handle_task_dependency_property(
                task_properties::TaskDependencyWrite::Blocking(access),
                value,
            )
            .await?;
        let mut affected_task_ids = change
            .reciprocal
            .iter()
            .filter_map(|snapshot| Uuid::parse_str(&snapshot.property.entity_id).ok())
            .collect::<Vec<_>>();
        affected_task_ids.extend(Uuid::parse_str(access.entity_id()).ok());
        affected_task_ids.sort_unstable();
        affected_task_ids.dedup();
        for reciprocal in &change.reciprocal {
            self.publish_property_event(Self::entity_property_updated_event(
                &reciprocal.property,
                &reciprocal.value,
                &reciprocal.previous_value,
                access,
                source.as_ref(),
                None,
            ));
        }
        self.publish_property_event(Self::entity_property_updated_event(
            &change.property,
            &change.value,
            &change.previous_value,
            access,
            source.as_ref(),
            None,
        ));
        Ok(super::model::EntityPropertyMutation {
            property: EntityPropertyWithDefinition {
                property: change.property,
                definition,
                value: change.value,
                options: None,
            },
            affected_task_ids,
        })
    }

    #[tracing::instrument(skip_all, err)]
    async fn apply_task_dependency_delta(
        &self,
        access: &ViewReceipt,
        primary_edit: Option<&EditReceipt>,
        property_definition_id: Uuid,
        delta: super::model::TaskDependencyDelta,
        source: Option<PropertyChangeSource>,
    ) -> Result<super::model::EntityPropertyMutation, PropertiesErr> {
        let subject = self.resolve_subject(access).await?;
        if subject.storage_entity_type != EntityType::Task
            || !matches!(
                property_definition_id,
                SystemPropertyKey::DEPENDS_ON_UUID | SystemPropertyKey::BLOCKING_UUID
            )
        {
            return Err(PropertiesErr::Validation(
                "Blocking must target a task".into(),
            ));
        }
        let definition = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or_else(|| {
                PropertiesErr::Validation("Blocking property definition not found".into())
            })?;

        let change = if property_definition_id == SystemPropertyKey::BLOCKING_UUID {
            self.handle_task_dependency_delta(
                task_properties::TaskDependencyWrite::Blocking(access),
                delta,
            )
            .await?
        } else {
            let edit = primary_edit.ok_or(PropertiesErr::PermissionDenied)?;
            if edit.entity() != access.entity() || edit.acting_user_id() != access.acting_user_id()
            {
                return Err(PropertiesErr::PermissionDenied);
            }
            self.handle_task_dependency_delta(
                task_properties::TaskDependencyWrite::BlockedBy(edit),
                delta,
            )
            .await?
        };
        let mut affected_task_ids = change
            .reciprocal
            .iter()
            .filter_map(|snapshot| Uuid::parse_str(&snapshot.property.entity_id).ok())
            .collect::<Vec<_>>();
        affected_task_ids.extend(Uuid::parse_str(access.entity_id()).ok());
        affected_task_ids.sort_unstable();
        affected_task_ids.dedup();
        for reciprocal in &change.reciprocal {
            self.publish_property_event(Self::entity_property_updated_event(
                &reciprocal.property,
                &reciprocal.value,
                &reciprocal.previous_value,
                access,
                source.as_ref(),
                None,
            ));
        }
        self.publish_property_event(Self::entity_property_updated_event(
            &change.property,
            &change.value,
            &change.previous_value,
            access,
            source.as_ref(),
            None,
        ));
        Ok(super::model::EntityPropertyMutation {
            property: EntityPropertyWithDefinition {
                property: change.property,
                definition,
                value: change.value,
                options: None,
            },
            affected_task_ids,
        })
    }

    #[tracing::instrument(skip_all)]
    async fn set_entity_property_with_effects(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
        source: Option<PropertyChangeSource>,
    ) -> Result<super::model::EntityPropertyMutation, PropertiesErr> {
        reject_derived_property(property_definition_id)?;
        require_generic_property_target(access.entity_type())?;
        let subject = self.resolve_subject(access).await?;
        let entity_id = access.entity_id();
        let entity_type = subject.storage_entity_type;

        // Get property definition to validate it exists and for validation
        let property_definition = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or_else(|| {
                PropertiesErr::Validation(format!(
                    "Property definition not found: {}",
                    property_definition_id
                ))
            })?;
        if entity_type == EntityType::Company {
            reject_company_deal_field(&property_definition)?;
        }
        self.require_definition_access(access.auth(), &property_definition)
            .await?;

        // Determine the value to set (if any) and validate
        let property_value = match &value {
            Some(set_value) => {
                // Validate that the request value is compatible with the property definition
                set_value
                    .validate_compatibility(
                        &property_definition.data_type,
                        property_definition.is_multi_select,
                    )
                    .map_err(|e| {
                        PropertiesErr::Validation(format!(
                            "Property value validation failed: {}",
                            e
                        ))
                    })?;

                // Convert SetPropertyValue to PropertyValue (JSONB format)
                Some(convert_set_property_value_to_property_value(set_value))
            }
            None => {
                tracing::debug!("no value provided, attaching property without value");
                None
            }
        };

        let writer_zone = match &value {
            Some(SetPropertyValue::Date { time_zone, .. }) => *time_zone,
            _ => None,
        };

        // Validate property options at service layer (before upserting)
        let option_ids = extract_option_ids_from_property_value(&property_value);
        if entity_type == EntityType::Initiative
            && property_definition_id == SystemPropertyKey::STATUS_UUID
            && option_ids.iter().any(|option_id| {
                !matches!(
                    StatusOption::from_uuid(*option_id),
                    Some(
                        StatusOption::NotStarted
                            | StatusOption::InProgress
                            | StatusOption::Completed
                    )
                )
            })
        {
            return Err(PropertiesErr::Validation(
                "Project status must be Not Started, In Progress, or Completed".to_string(),
            ));
        }
        if !option_ids.is_empty() {
            self.validate_property_options(property_definition_id, &option_ids)
                .await?;
        }

        // A Status option outside the task's catalog becomes the task's own:
        // a system option through the deprecated legacy write, another
        // catalog's (such as a template captured elsewhere) directly.
        // The stored rows go back with the result, so a reader gets the
        // option's group, owner and source without looking it up.
        let mut status_options = None;
        let property_value = match property_value {
            Some(PropertyValue::SelectOption(options))
                if entity_type == EntityType::Task
                    && property_definition_id == SystemPropertyKey::STATUS_UUID =>
            {
                let mut stored = Vec::with_capacity(options.len());
                for option in options {
                    stored.push(if is_system_status_option(option) {
                        self.legacy_status_option(access, source.as_ref(), option)
                            .await?
                    } else {
                        self.repository
                            .task_catalog_status_option(access.entity_id(), option)
                            .await
                            .map_err(anyhow::Error::from)?
                    });
                }
                let ids = stored.iter().map(|option| option.id).collect();
                status_options = Some(stored);
                Some(PropertyValue::SelectOption(ids))
            }
            other => other,
        };

        // Check if this property can be attached to the given entity type
        if !is_property_applicable_to(property_definition_id, entity_type) {
            return Err(PropertiesErr::Validation(
                "This property cannot be attached to this entity type".to_string(),
            ));
        }

        // Relationship writes update both sides transactionally and return the
        // primary entity's canonical assignment from that transaction.
        if matches!(
            property_definition_id,
            SystemPropertyKey::PARENT_TASK_UUID
                | SystemPropertyKey::SUBTASKS_UUID
                | SystemPropertyKey::DEPENDS_ON_UUID
                | SystemPropertyKey::BLOCKING_UUID
        ) && entity_type == EntityType::Task
        {
            // Keep this large relationship future out of the generic setter's
            // state machine, which also owns date ordering and derived writes.
            let change = Box::pin(self.handle_task_relationship_property(
                access,
                property_definition_id,
                value,
            ))
            .await?;
            let mut affected_task_ids = change
                .reciprocal
                .iter()
                .filter_map(|snapshot| Uuid::parse_str(&snapshot.property.entity_id).ok())
                .collect::<Vec<_>>();
            affected_task_ids.extend(Uuid::parse_str(entity_id).ok());
            affected_task_ids.sort_unstable();
            affected_task_ids.dedup();
            for reciprocal in &change.reciprocal {
                self.publish_property_event(Self::entity_property_updated_event(
                    &reciprocal.property,
                    &reciprocal.value,
                    &reciprocal.previous_value,
                    access,
                    source.as_ref(),
                    None,
                ));
            }
            self.publish_property_event(Self::entity_property_updated_event(
                &change.property,
                &change.value,
                &change.previous_value,
                access,
                source.as_ref(),
                None,
            ));
            return Ok(super::model::EntityPropertyMutation {
                property: EntityPropertyWithDefinition {
                    property: change.property,
                    definition: property_definition,
                    value: change.value,
                    options: None,
                },
                affected_task_ids,
            });
        }

        if property_definition_id == SystemPropertyKey::ASSIGNEES_UUID
            && matches!(entity_type, EntityType::Task | EntityType::Initiative)
        {
            self.check_agent_assignees(access, entity_type, property_value.as_ref())
                .await?;
        }

        self.check_crm_references(
            access,
            entity_type,
            property_definition_id,
            property_value.as_ref(),
        )
        .await?;

        if property_definition_id == SystemPropertyKey::ASSIGNEES_UUID
            && entity_type == EntityType::Task
        {
            self.handle_task_assignees_property(entity_id, value, access.acting_user_id())
                .await?;
        }

        let property_value = if property_definition_id == SystemPropertyKey::PROJECT_UUID
            && entity_type == EntityType::Task
        {
            self.validate_task_project(access, property_value).await?
        } else {
            property_value
        };

        if property_definition_id == SystemPropertyKey::ASSIGNEES_UUID
            && entity_type == EntityType::Initiative
        {
            self.handle_initiative_assignees_property(access, &property_value)
                .await?;
        }

        let property_value = self
            .keep_start_on_or_before_due(
                access,
                entity_type,
                property_definition_id,
                property_value,
                source.as_ref(),
                writer_zone,
            )
            .await?;

        // Completion admission and persistence share the storage transaction,
        // including legacy writers protected by the database invariant. The
        // option's category, read there, decides whether the write completes.
        let task_status_write = entity_type == EntityType::Task
            && property_definition_id == SystemPropertyKey::STATUS_UUID
            && property_value.is_some();
        let completion_span = if task_status_write {
            tracing::info_span!("tasks.completion.check", task_id = entity_id)
        } else {
            tracing::Span::none()
        };
        let snapshot = self
            .repository
            .upsert_entity_property(
                entity_id,
                entity_type,
                property_definition_id,
                property_value.clone(),
            )
            .instrument(completion_span)
            .await
            .map_err(anyhow::Error::from)?;

        self.publish_property_event(Self::entity_property_updated_event(
            &snapshot.property,
            &property_value,
            &snapshot.previous_value,
            access,
            source.as_ref(),
            None,
        ));

        Ok(super::model::EntityPropertyMutation {
            property: EntityPropertyWithDefinition {
                property: snapshot.property,
                definition: property_definition,
                value: property_value,
                options: status_options,
            },
            affected_task_ids: Vec::new(),
        })
    }

    #[tracing::instrument(skip(self, acting_user, value), err)]
    async fn check_new_entity_assignees(
        &self,
        acting_user: Option<&MacroUserIdStr<'static>>,
        entity_type: EntityType,
        value: &SetPropertyValue,
    ) -> Result<(), PropertiesErr> {
        value
            .validate_compatibility(&DataType::Entity, true)
            .map_err(|error| {
                PropertiesErr::Validation(format!("Property value validation failed: {error}"))
            })?;
        let value = convert_set_property_value_to_property_value(value);
        self.check_new_agent_assignees(acting_user, entity_type, Some(&value))
            .await
    }

    #[tracing::instrument(
        skip(self, access),
        fields(
            entity_id = %access.entity_id(),
            entity_type = ?access.entity_type(),
            property_definition_id = %property_definition_id,
            attached = tracing::field::Empty
        ),
        err
    )]
    async fn attach_entity_property(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
    ) -> Result<(), PropertiesErr> {
        reject_derived_property(property_definition_id)?;
        require_generic_property_target(access.entity_type())?;
        let subject = self.resolve_subject(access).await?;
        let property_definition = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or_else(|| {
                PropertiesErr::Validation(format!(
                    "Property definition not found: {}",
                    property_definition_id
                ))
            })?;
        reject_company_deal_field(&property_definition)?;
        self.require_definition_access(access.auth(), &property_definition)
            .await?;
        if !is_property_applicable_to(property_definition_id, subject.storage_entity_type) {
            return Err(PropertiesErr::Validation(
                "This property cannot be attached to this entity type".to_string(),
            ));
        }
        let attached = self
            .repository
            .attach_entity_property_if_absent(
                access.entity_id(),
                subject.storage_entity_type,
                property_definition_id,
            )
            .await
            .map_err(anyhow::Error::from)?;
        tracing::Span::current().record("attached", attached);
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn inherit_project_agent_assignees(
        &self,
        project: &ViewReceipt,
        task: &EditReceipt,
    ) -> Result<(), PropertiesErr> {
        if project.entity_type() != AccessEntityType::Initiative
            || task.entity_type() != AccessEntityType::Document
        {
            return Err(PropertiesErr::Validation(
                "Agent inheritance requires a project and a task".to_string(),
            ));
        }
        let same_actor = match (project.auth(), task.auth()) {
            (EntityAccessAuth::Authenticated(project), EntityAccessAuth::Authenticated(task)) => {
                project == task
            }
            (EntityAccessAuth::Bot(project), EntityAccessAuth::Bot(task)) => project == task,
            (EntityAccessAuth::Internal, EntityAccessAuth::Internal) => true,
            _ => false,
        };
        if !same_actor {
            return Err(PropertiesErr::PermissionDenied);
        }
        if self.resolve_subject(task).await?.storage_entity_type != EntityType::Task {
            // Membership events may outlive the document's task subtype.
            return Ok(());
        }

        let Some(PropertyValue::EntityRef(references)) = self
            .get_system_property_value(project, SystemPropertyKey::Assignees)
            .await
            .map_err(inheritance_error)?
        else {
            return Ok(());
        };
        // A project holds one agent; one saved before that rule may hold
        // several, and then the last listed is passed on.
        let Some(agent) = references.into_iter().rev().find(|reference| {
            reference.entity_type == EntityType::User
                && BotIdStr::parse_from_str(&reference.entity_id).is_ok()
        }) else {
            return Ok(());
        };

        // A task that already has an agent keeps it.
        let Some(mutation) = self
            .repository
            .add_agent_assignee_unless_assigned(
                task.entity_id(),
                EntityType::Task,
                SystemPropertyKey::ASSIGNEES_UUID,
                agent,
            )
            .await
            .map_err(|error| inheritance_error(anyhow::Error::from(error).into()))?
        else {
            return Ok(());
        };
        if mutation.value != mutation.previous_value {
            self.publish_property_event(Self::entity_property_updated_event(
                &mutation.property,
                &mutation.value,
                &mutation.previous_value,
                task,
                None,
                Uuid::parse_str(project.entity_id()).ok(),
            ));
        }
        Ok(())
    }

    #[tracing::instrument(
        skip(self, access),
        fields(
            entity_id = %access.entity_id(),
            entity_type = ?access.entity_type(),
            property_definition_id = %property_definition_id,
            option_id = %option_id
        )
    )]
    async fn add_entity_property_option(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> Result<(), PropertiesErr> {
        reject_derived_property(property_definition_id)?;
        require_generic_property_target(access.entity_type())?;
        let property_definition = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or_else(|| {
                PropertiesErr::Validation(format!(
                    "Property definition not found: {}",
                    property_definition_id
                ))
            })?;

        if access.entity_type() == AccessEntityType::CrmCompany {
            reject_company_deal_field(&property_definition)?;
        }
        self.require_definition_access(access.auth(), &property_definition)
            .await?;
        if !property_definition.is_multi_select {
            return Err(PropertiesErr::Validation(
                "Option add/remove is only supported for multi-select properties".to_string(),
            ));
        }

        let subject = self.resolve_subject(access).await?;
        if !is_property_applicable_to(property_definition_id, subject.storage_entity_type) {
            return Err(PropertiesErr::Validation(
                "This property cannot be attached to this entity type".to_string(),
            ));
        }

        self.validate_property_options(property_definition_id, &[option_id])
            .await?;

        let mutation = self
            .repository
            .add_entity_property_option(
                access.entity_id(),
                subject.storage_entity_type,
                property_definition_id,
                option_id,
            )
            .await
            .map_err(anyhow::Error::from)?;

        self.publish_property_event(Self::entity_property_updated_event(
            &mutation.property,
            &mutation.value,
            &mutation.previous_value,
            access,
            None,
            None,
        ));

        Ok(())
    }

    #[tracing::instrument(
        skip(self, access),
        fields(
            entity_id = %access.entity_id(),
            entity_type = ?access.entity_type(),
            property_definition_id = %property_definition_id,
            option_id = %option_id
        )
    )]
    async fn remove_entity_property_option(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> Result<(), PropertiesErr> {
        reject_derived_property(property_definition_id)?;
        require_generic_property_target(access.entity_type())?;
        let subject = self.resolve_subject(access).await?;
        self.check_value_removal(
            access.auth(),
            property_definition_id,
            subject.storage_entity_type,
        )
        .await?;
        let mutation = self
            .repository
            .remove_entity_property_option(
                access.entity_id(),
                subject.storage_entity_type,
                property_definition_id,
                option_id,
            )
            .await
            .map_err(anyhow::Error::from)?;

        if let Some(mutation) = mutation {
            self.publish_property_event(Self::entity_property_updated_event(
                &mutation.property,
                &mutation.value,
                &mutation.previous_value,
                access,
                None,
                None,
            ));
        }

        Ok(())
    }

    #[tracing::instrument(
        skip(self, access, updates),
        fields(
            entity_id = %access.entity_id(),
            entity_type = ?access.entity_type(),
            property_count = updates.len()
        ),
        err
    )]
    async fn bulk_update_entity_property_options(
        &self,
        access: &EditReceipt,
        updates: Vec<EntityPropertyOptionUpdate>,
    ) -> Result<Vec<EntityPropertyOptionSelection>, PropertiesErr> {
        if updates.iter().any(|update| {
            matches!(
                update.property_definition_id,
                SystemPropertyKey::DEPENDS_ON_UUID | SystemPropertyKey::BLOCKING_UUID
            )
        }) {
            return Err(PropertiesErr::DependencyOptionDeltaUnsupported);
        }
        for update in &updates {
            reject_derived_property(update.property_definition_id)?;
        }
        require_generic_property_target(access.entity_type())?;
        let subject = self.resolve_subject(access).await?;
        let entity_type = subject.storage_entity_type;

        // Validate every property up front so an invalid option never triggers a
        // partial write: the persistence below is a single transaction and only
        // runs once all properties pass.
        let mut definitions = Vec::with_capacity(updates.len());
        for update in &updates {
            let property_definition = self
                .repository
                .get_property_definition(update.property_definition_id)
                .await
                .map_err(anyhow::Error::from)?
                .ok_or_else(|| {
                    PropertiesErr::Validation(format!(
                        "Property definition not found: {}",
                        update.property_definition_id
                    ))
                })?;
            definitions.push(property_definition);
        }
        let owners = definitions
            .iter()
            .map(|definition| (definition.id, &definition.owner))
            .collect::<Vec<_>>();
        let visible = self.visible_definition_ids(access.auth(), &owners).await?;
        for (update, property_definition) in updates.iter().zip(&definitions) {
            if entity_type == EntityType::Company {
                reject_company_deal_field(property_definition)?;
            }
            if !visible.contains(&property_definition.id) {
                return Err(PropertiesErr::NotFound);
            }
            if !property_definition.is_multi_select {
                return Err(PropertiesErr::Validation(
                    "Option add/remove is only supported for multi-select properties".to_string(),
                ));
            }

            if !is_property_applicable_to(update.property_definition_id, entity_type) {
                return Err(PropertiesErr::Validation(
                    "This property cannot be attached to this entity type".to_string(),
                ));
            }

            // Only additions need option validation; removing an id that is not a
            // valid option is a harmless no-op. Dedupe first so an accidentally
            // repeated id is not miscounted as an invalid one.
            let mut add_option_ids = update.add_option_ids.clone();
            add_option_ids.sort();
            add_option_ids.dedup();
            self.validate_property_options(update.property_definition_id, &add_option_ids)
                .await?;
        }

        let selections = self
            .repository
            .bulk_update_entity_property_options(access.entity_id(), entity_type, &updates)
            .await
            .map_err(anyhow::Error::from)?;

        self.publish_entity_property_selection_events(&selections, access);

        Ok(selections)
    }

    #[tracing::instrument(
        skip(self, access, add_option_ids, remove_option_ids),
        fields(
            entity_count = access.len(),
            property_definition_id = %property_definition_id,
            add_count = add_option_ids.len(),
            remove_count = remove_option_ids.len(),
        ),
        err
    )]
    async fn bulk_update_entities_property_options(
        &self,
        access: &[EditReceipt],
        property_definition_id: Uuid,
        add_option_ids: Vec<Uuid>,
        remove_option_ids: Vec<Uuid>,
    ) -> Result<Vec<EntityOptionUpdateOutcome>, PropertiesErr> {
        if matches!(
            property_definition_id,
            SystemPropertyKey::DEPENDS_ON_UUID | SystemPropertyKey::BLOCKING_UUID
        ) {
            return Err(PropertiesErr::DependencyOptionDeltaUnsupported);
        }
        if access.is_empty() {
            return Ok(Vec::new());
        }
        reject_derived_property(property_definition_id)?;
        // Validate the shared delta once. A missing property, a single-select
        // property, or an invalid added option is a client error in the request
        // itself, so it fails the whole call rather than producing per-entity
        // failures.
        let property_definition = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or_else(|| {
                PropertiesErr::Validation(format!(
                    "Property definition not found: {}",
                    property_definition_id
                ))
            })?;

        let mut definition_access = HashMap::new();
        for receipt in access {
            let viewer = definition_viewer(receipt.auth());
            if let std::collections::hash_map::Entry::Vacant(entry) =
                definition_access.entry(viewer)
            {
                let visible = self
                    .visible_definition_ids(
                        receipt.auth(),
                        &[(property_definition.id, &property_definition.owner)],
                    )
                    .await?;
                entry.insert(visible.contains(&property_definition.id));
            }
        }
        if !definition_access.values().any(|visible| *visible) {
            return Ok(access
                .iter()
                .map(|_| EntityOptionUpdateOutcome::Failed {
                    message: PropertiesErr::NotFound.to_string(),
                })
                .collect());
        }

        // The shared delta is invalid for the entire call if it targets a
        // frozen Company field. Other targets keep ordinary option validation.
        if access
            .iter()
            .any(|receipt| receipt.entity_type() == AccessEntityType::CrmCompany)
        {
            reject_company_deal_field(&property_definition)?;
        }
        if !property_definition.is_multi_select {
            return Err(PropertiesErr::Validation(
                "Option add/remove is only supported for multi-select properties".to_string(),
            ));
        }

        // Only additions need option validation; removing an unknown id is a
        // harmless no-op. Dedupe first so a repeated id is not miscounted.
        let mut validated_add_ids = add_option_ids.clone();
        validated_add_ids.sort();
        validated_add_ids.dedup();
        self.validate_property_options(property_definition_id, &validated_add_ids)
            .await?;

        // Resolve every subject in one batch (one document-subtype lookup).
        let subjects = self.resolve_subjects(access).await?;

        let update = EntityPropertyOptionUpdate {
            property_definition_id,
            add_option_ids,
            remove_option_ids,
        };

        // Acquire per-entity row locks in a consistent order across callers so
        // two cross-entity updates touching overlapping entities can't deadlock.
        // Each entity is its own transaction, so outcomes are still returned
        // aligned to the input order.
        let mut order: Vec<usize> = (0..subjects.len()).collect();
        order.sort_by_key(|&index| {
            (
                subjects[index].canonical_key.entity_id.clone(),
                format!("{:?}", subjects[index].storage_entity_type),
            )
        });

        let mut outcomes: Vec<Option<EntityOptionUpdateOutcome>> =
            (0..subjects.len()).map(|_| None).collect();
        for index in order {
            if let Err(error) = require_generic_property_target(access[index].entity_type()) {
                outcomes[index] = Some(EntityOptionUpdateOutcome::Failed {
                    message: match error {
                        PropertiesErr::Validation(message) => message,
                        other => other.to_string(),
                    },
                });
                continue;
            }
            if definition_access.get(&definition_viewer(access[index].auth())) != Some(&true) {
                outcomes[index] = Some(EntityOptionUpdateOutcome::Failed {
                    message: PropertiesErr::NotFound.to_string(),
                });
                continue;
            }
            let subject = &subjects[index];
            let entity_id = subject.canonical_key.entity_id.as_str();
            let entity_type = subject.storage_entity_type;

            if !is_property_applicable_to(property_definition_id, entity_type) {
                outcomes[index] = Some(EntityOptionUpdateOutcome::Failed {
                    message: "This property cannot be attached to this entity type".to_string(),
                });
                continue;
            }

            let update_result = self
                .repository
                .bulk_update_entity_property_options(
                    entity_id,
                    entity_type,
                    std::slice::from_ref(&update),
                )
                .await
                .map_err(anyhow::Error::from);

            match update_result {
                Ok(selections) => {
                    let option_ids = selections
                        .last()
                        .map(|selection| selection.option_ids.clone())
                        .unwrap_or_default();
                    self.publish_entity_property_selection_events(&selections, &access[index]);
                    outcomes[index] = Some(EntityOptionUpdateOutcome::Applied { option_ids });
                }
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        entity_id = %entity_id,
                        "failed to apply bulk option delta to entity"
                    );
                    outcomes[index] = Some(EntityOptionUpdateOutcome::Failed {
                        message: error.to_string(),
                    });
                }
            }
        }

        Ok(outcomes
            .into_iter()
            .map(|outcome| outcome.expect("every subject yields an outcome"))
            .collect())
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn get_property_definition(
        &self,
        property_definition_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> Result<PropertyDefinition, PropertiesErr> {
        let definition = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::NotFound)?;

        if !definition.is_system {
            self.repository
                .get_property_definition_with_owner(
                    property_definition_id,
                    user_id,
                    team_id_from_receipt(team),
                )
                .await
                .map_err(anyhow::Error::from)?
                .ok_or(PropertiesErr::NotFound)?;
        }

        Ok(definition)
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn list_property_definitions(
        &self,
        team: Option<&TeamReceipt>,
        user_id: Option<&MacroUserIdStr<'_>>,
        include_system: bool,
        for_entity_type: Option<EntityType>,
    ) -> Result<Vec<PropertyDefinition>, PropertiesErr> {
        let definitions = self
            .repository
            .list_property_definitions(team_id_from_receipt(team), user_id, include_system)
            .await
            .map_err(anyhow::Error::from)?;

        Ok(definitions
            .into_iter()
            .filter(|d| {
                for_entity_type != Some(EntityType::Company) || !is_company_deal_property(d)
            })
            .filter(|d| {
                for_entity_type
                    .map(|et| is_property_applicable_to(d.id, et))
                    .unwrap_or(true)
            })
            .collect())
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn list_property_definitions_with_options(
        &self,
        team: Option<&TeamReceipt>,
        user_id: Option<&MacroUserIdStr<'_>>,
        include_system: bool,
        for_entity_type: Option<EntityType>,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, PropertiesErr> {
        let definitions = self
            .repository
            .list_property_definitions_with_options(
                team_id_from_receipt(team),
                user_id,
                include_system,
            )
            .await
            .map_err(anyhow::Error::from)?;

        Ok(definitions
            .into_iter()
            .filter(|d| {
                for_entity_type != Some(EntityType::Company)
                    || !is_company_deal_property(&d.definition)
            })
            .filter(|d| {
                for_entity_type
                    .map(|et| is_property_applicable_to(d.definition.id, et))
                    .unwrap_or(true)
            })
            .collect())
    }

    #[tracing::instrument(skip(self, team, request, user_id), fields(display_name = %request.display_name), err)]
    async fn create_property_definition(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        request: &CreatePropertyDefinitionRequest,
    ) -> Result<PropertyDefinition, PropertiesErr> {
        // Derive the owner from the authenticated caller - clients never supply owner ids.
        let owner = match request.scope {
            CreatePropertyScope::User => PropertyDefinitionOwner::User(user_id),
            CreatePropertyScope::Team => PropertyDefinitionOwner::Team(
                team_id_from_receipt(team).ok_or(PropertiesErr::TeamMembershipRequired)?,
            ),
        };

        if let Err(err) = request.validate() {
            return Err(PropertiesErr::Validation(err.to_string()));
        }

        if let Some(built_in) = built_in_property_named(&request.display_name) {
            return Err(PropertiesErr::ReservedName(built_in));
        }

        let property_options = match &request.data_type {
            PropertyDataType::SelectString { options, .. } => options
                .iter()
                .map(|opt| {
                    build_property_option(
                        opt.display_order,
                        PropertyOptionValue::String(opt.value.clone()),
                    )
                })
                .collect(),
            PropertyDataType::SelectNumber { options, .. } => options
                .iter()
                .map(|opt| {
                    build_property_option(opt.display_order, PropertyOptionValue::Number(opt.value))
                })
                .collect(),
            _ => Vec::new(),
        };

        let property = match self
            .repository
            .create_property_definition(
                owner,
                &request.display_name,
                request.data_type.to_data_type(),
                request.data_type.is_multi_select(),
                request.data_type.specific_entity_type(),
                property_options,
            )
            .await
            .map_err(anyhow::Error::from)?
        {
            CreatePropertyDefinitionOutcome::Created(property) => property,
            CreatePropertyDefinitionOutcome::DuplicateName => {
                return Err(PropertiesErr::DuplicateDefinitionName);
            }
            CreatePropertyDefinitionOutcome::DuplicateOptionValue => {
                return Err(PropertiesErr::DuplicateOptionValue);
            }
        };

        tracing::info!(
            property_id = %property.id,
            data_type = ?property.data_type,
            "successfully created property definition"
        );

        self.publish_property_event(Self::property_created_event(&property, user_id));

        Ok(property)
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn delete_property_definition(
        &self,
        property_definition_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> Result<(), PropertiesErr> {
        // First check if the property exists and if it's a system property.
        let property = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::NotFound)?;

        if property.is_system || SystemPropertyKey::is_system_uuid(property_definition_id) {
            return Err(PropertiesErr::SystemPropertyNotModifiable);
        }

        // Then verify ownership.
        self.repository
            .get_property_definition_with_owner(
                property_definition_id,
                user_id,
                team_id_from_receipt(team),
            )
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::NotFound)?;

        self.repository
            .delete_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?;

        tracing::info!("successfully deleted property definition");

        self.publish_property_event(PropertyMacroEvent::deleted(PropertyDeletedMetadata {
            property_definition_id: property.id,
            actor_user_id: Some(user_id.clone().into_owned()),
            owner: property.owner,
            display_name: property.display_name,
            data_type: property.data_type,
        }));

        Ok(())
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn get_property_options(
        &self,
        property_definition_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> Result<Vec<PropertyOption>, PropertiesErr> {
        let definition = self
            .repository
            .get_property_definition(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::NotFound)?;

        if !definition.is_system {
            self.repository
                .get_property_definition_with_owner(
                    property_definition_id,
                    user_id,
                    team_id_from_receipt(team),
                )
                .await
                .map_err(anyhow::Error::from)?
                .ok_or(PropertiesErr::NotFound)?;
        }

        // The visible read keeps owned options to the caller and its team.
        let mut options = self
            .repository
            .get_visible_property_options_batch(
                &[property_definition_id],
                user_id,
                team_id_from_receipt(team),
            )
            .await
            .map_err(anyhow::Error::from)?;

        Ok(options.remove(&property_definition_id).unwrap_or_default())
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn get_property_options_batch(
        &self,
        property_definition_ids: &[Uuid],
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> Result<HashMap<Uuid, Vec<PropertyOption>>, PropertiesErr> {
        Ok(self
            .repository
            .get_visible_property_options_batch(
                property_definition_ids,
                user_id,
                team_id_from_receipt(team),
            )
            .await
            .map_err(anyhow::Error::from)?)
    }

    // The request is never recorded: an option value can be a tag name.
    #[tracing::instrument(skip(self, team, request, user_id), err)]
    async fn add_property_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        request: &AddPropertyOptionRequest,
    ) -> Result<PropertyOption, PropertiesErr> {
        let (display_order, option_value, color, owner) = self
            .prepare_property_option(user_id, team, property_definition_id, request)
            .await?;

        let option = self
            .repository
            .create_property_option(property_definition_id, display_order, option_value, color)
            .await
            .map_err(anyhow::Error::from)?;

        tracing::info!(
            option_id = %option.id,
            display_order = option.display_order,
            "successfully added property option"
        );

        self.publish_property_event(Self::property_option_created_event(
            &option, &owner, user_id,
        ));

        Ok(option)
    }

    #[tracing::instrument(
        skip(self, user_id, team, request),
        fields(request = ?request),
        err
    )]
    async fn add_property_option_with_id(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        option_id: Uuid,
        request: &AddPropertyOptionRequest,
    ) -> Result<PropertyOption, PropertiesErr> {
        if option_id.is_nil() {
            return Err(PropertiesErr::Validation(
                "option id must not be nil".to_string(),
            ));
        }
        let (display_order, option_value, color, owner) = self
            .prepare_property_option(user_id, team, property_definition_id, request)
            .await?;

        match self
            .repository
            .create_property_option_with_id(
                option_id,
                property_definition_id,
                display_order,
                option_value,
                color,
            )
            .await
            .map_err(anyhow::Error::from)?
        {
            CreatePropertyOptionWithIdOutcome::Created(option) => {
                tracing::info!(
                    option_id = %option.id,
                    display_order = option.display_order,
                    "successfully added property option"
                );
                self.publish_property_event(Self::property_option_created_event(
                    &option, &owner, user_id,
                ));
                return Ok(option);
            }
            CreatePropertyOptionWithIdOutcome::DuplicateValue => {
                return Err(PropertiesErr::DuplicateOptionValue);
            }
            CreatePropertyOptionWithIdOutcome::IdTaken => {}
        }

        // The id is taken. The client minted it for this add, so an option of
        // this definition under it is this add's own, made by an earlier try:
        // answer with it as it stands now, renamed or recolored since or not.
        // An id on another definition's option is refused.
        let existing = self
            .repository
            .get_property_option(option_id)
            .await
            .map_err(anyhow::Error::from)?;
        match existing {
            Some(option) if option.property_definition_id == property_definition_id => {
                tracing::info!(option_id = %option.id, "property option add replayed");
                Ok(option)
            }
            _ => Err(PropertiesErr::Validation(
                "option id is already in use".to_string(),
            )),
        }
    }

    async fn get_or_create_property_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        request: &AddPropertyOptionRequest,
    ) -> Result<PropertyOption, PropertiesErr> {
        let (display_order, option_value, color, owner) = self
            .prepare_property_option(user_id, team, property_definition_id, request)
            .await?;
        let result = self
            .repository
            .get_or_create_property_option(
                property_definition_id,
                display_order,
                option_value,
                color,
            )
            .await
            .map_err(anyhow::Error::from)?;
        if result.created {
            self.publish_property_event(Self::property_option_created_event(
                &result.option,
                &owner,
                user_id,
            ));
        }
        Ok(result.option)
    }

    #[tracing::instrument(skip(self, team, request, user_id), fields(request = ?request), err)]
    async fn update_property_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        option_id: Uuid,
        request: &UpdatePropertyOptionRequest,
    ) -> Result<PropertyOption, PropertiesErr> {
        let definition = self
            .owned_modifiable_definition(
                property_definition_id,
                user_id,
                team_id_from_receipt(team),
            )
            .await?;

        let option = self
            .repository
            .get_property_option(option_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::OptionNotFound)?;

        if option.property_definition_id != property_definition_id {
            return Err(PropertiesErr::OptionNotFound);
        }

        let new_value = match &request.value {
            Some(value) => match definition.data_type {
                DataType::SelectString | DataType::Tag => {
                    if value.trim().is_empty() {
                        return Err(PropertiesErr::Validation(
                            "value cannot be empty".to_string(),
                        ));
                    }
                    PropertyOptionValue::String(value.clone())
                }
                _ => {
                    return Err(PropertiesErr::Validation(
                        "value updates are only supported for string and tag options".to_string(),
                    ));
                }
            },
            None => option.value.clone(),
        };

        let new_color = request.color.clone().or_else(|| option.color.clone());
        validate_option_color(
            &definition.data_type,
            request.color.as_deref(),
            new_color.as_deref(),
        )?;

        let new_display_order = request.display_order.unwrap_or(option.display_order);

        match self
            .repository
            .update_property_option(option_id, new_value, new_color, new_display_order)
            .await
            .map_err(anyhow::Error::from)?
        {
            UpdatePropertyOptionOutcome::Updated(updated) => {
                self.publish_property_event(Self::property_option_updated_event(
                    &updated,
                    &definition.owner,
                    user_id,
                ));
                Ok(updated)
            }
            UpdatePropertyOptionOutcome::NotFound => Err(PropertiesErr::OptionNotFound),
            UpdatePropertyOptionOutcome::DuplicateValue => Err(PropertiesErr::DuplicateOptionValue),
        }
    }

    #[tracing::instrument(skip(self, team, plan, user_id), err)]
    async fn replace_property_options(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        plan: PropertyOptionReplacePlan,
    ) -> Result<Vec<PropertyOption>, PropertiesErr> {
        let definition = self
            .owned_modifiable_definition(
                property_definition_id,
                user_id,
                team_id_from_receipt(team),
            )
            .await?;
        if definition.data_type != DataType::SelectString {
            return Err(PropertiesErr::Validation(
                "option replacement is only supported for string select properties".to_string(),
            ));
        }
        let values = plan
            .rewrite
            .iter()
            .map(|rewrite| &rewrite.value)
            .chain(plan.insert.iter().map(|insert| &insert.value));
        for value in values {
            match value {
                PropertyOptionValue::String(text) if !text.trim().is_empty() => {}
                _ => {
                    return Err(PropertiesErr::Validation(
                        "option values must be non-empty strings".to_string(),
                    ));
                }
            }
        }

        let before = self
            .repository
            .get_property_options(property_definition_id)
            .await
            .map_err(anyhow::Error::from)?;

        let (after, mutations) = match self
            .repository
            .replace_property_options(property_definition_id, &plan)
            .await
            .map_err(anyhow::Error::from)?
        {
            PropertyOptionReplaceOutcome::Replaced { options, mutations } => (options, mutations),
            PropertyOptionReplaceOutcome::OptionNotFound => {
                return Err(PropertiesErr::OptionNotFound);
            }
            PropertyOptionReplaceOutcome::DuplicateValue => {
                return Err(PropertiesErr::DuplicateOptionValue);
            }
        };

        for option in before.iter().filter(|o| plan.delete.contains(&o.id)) {
            self.publish_property_event(Self::property_option_deleted_event(
                option,
                &definition.owner,
                user_id,
            ));
        }
        for option in &after {
            let event = if plan.rewrite.iter().any(|r| r.option_id == option.id) {
                Self::property_option_updated_event(option, &definition.owner, user_id)
            } else if before.iter().any(|o| o.id == option.id) {
                continue;
            } else {
                Self::property_option_created_event(option, &definition.owner, user_id)
            };
            self.publish_property_event(event);
        }
        self.publish_option_change_events(&mutations, user_id);
        Ok(after)
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn delete_property_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> Result<(), PropertiesErr> {
        let team_id = team_id_from_receipt(team);
        let definition = match self
            .owned_modifiable_definition(property_definition_id, user_id, team_id)
            .await
        {
            Err(PropertiesErr::NotFound) => {
                return Err(self
                    .missing_option(option_id, user_id, team_id, PropertiesErr::NotFound)
                    .await?);
            }
            other => other?,
        };

        let option = self
            .repository
            .get_property_option(option_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::OptionNotFound)?;

        if option.property_definition_id != property_definition_id {
            return Err(self
                .elsewhere_or(
                    Some(option),
                    user_id,
                    team_id,
                    PropertiesErr::OptionNotFound,
                )
                .await?);
        }

        let Some(mutations) = self
            .repository
            .delete_property_option(property_definition_id, option_id)
            .await
            .map_err(anyhow::Error::from)?
        else {
            // Moved (a promotion) or deleted since it was read.
            return Err(self
                .missing_option(option_id, user_id, team_id, PropertiesErr::OptionNotFound)
                .await?);
        };

        tracing::info!(
            entities_updated = mutations.len(),
            "successfully deleted property option"
        );
        self.publish_property_event(Self::property_option_deleted_event(
            &option,
            &definition.owner,
            user_id,
        ));
        self.publish_option_change_events(&mutations, user_id);

        Ok(())
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn list_tag_sets(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> Result<Vec<TagSet>, PropertiesErr> {
        let mut sets = Vec::new();

        let user_definition = self
            .repository
            .get_tag_definition(PropertyDefinitionOwner::User(user_id))
            .await
            .map_err(anyhow::Error::from)?;
        sets.push(self.build_tag_set(TagScope::User, user_definition).await?);

        if let Some(team_id) = team_id_from_receipt(team) {
            let team_definition = self
                .repository
                .get_tag_definition(PropertyDefinitionOwner::Team(team_id))
                .await
                .map_err(anyhow::Error::from)?;
            sets.push(self.build_tag_set(TagScope::Team, team_definition).await?);
        }

        Ok(sets)
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn ensure_tag_set(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        scope: TagScope,
    ) -> Result<TagSet, PropertiesErr> {
        let owner = match scope {
            TagScope::User => PropertyDefinitionOwner::User(user_id),
            TagScope::Team => PropertyDefinitionOwner::Team(
                team_id_from_receipt(team).ok_or(PropertiesErr::TeamMembershipRequired)?,
            ),
        };

        let result = self
            .repository
            .get_or_create_tag_definition(owner)
            .await
            .map_err(anyhow::Error::from)?;

        if result.created {
            self.publish_property_event(Self::property_created_event(&result.definition, user_id));
        }

        self.build_tag_set(scope, Some(result.definition)).await
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn promote_tag_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        option_id: Uuid,
    ) -> Result<PropertyOption, PropertiesErr> {
        let (_, source_definition) = self.owned_personal_tag_option(option_id, user_id).await?;
        let target_definition = self.target_team_tag_definition(user_id, team).await?;

        let outcome = self
            .repository
            .promote_tag_option(option_id, source_definition.id, target_definition.id)
            .await
            .map_err(anyhow::Error::from)?;

        let remap = match outcome {
            TagPromotionOutcome::Promoted(remap) => remap,
            TagPromotionOutcome::Conflict(conflict) => {
                tracing::info!(
                    conflicting_option_id = %conflict.id,
                    "team already has a label with that name"
                );
                return Err(PropertiesErr::ConflictingTeamLabel(Box::new(conflict)));
            }
        };

        tracing::info!(
            entities_retagged = remap.mutations.len(),
            "promoted personal label to the team tag set"
        );

        // The option keeps its id, so this reports the same label now hanging
        // off the team definition rather than a newly created one.
        self.publish_property_event(Self::property_option_updated_event(
            &remap.option,
            &target_definition.owner,
            user_id,
        ));
        self.publish_option_change_events(&remap.mutations, user_id);

        Ok(remap.option)
    }

    #[tracing::instrument(skip(self, team, user_id), err)]
    async fn merge_tag_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        option_id: Uuid,
        target_option_id: Uuid,
    ) -> Result<PropertyOption, PropertiesErr> {
        if option_id == target_option_id {
            return Err(PropertiesErr::Validation(
                "cannot merge a label into itself".to_string(),
            ));
        }

        let (source_option, source_definition) =
            self.owned_personal_tag_option(option_id, user_id).await?;
        let target_definition = self.target_team_tag_definition(user_id, team).await?;

        let remap = self
            .repository
            .merge_tag_option(
                option_id,
                source_definition.id,
                target_option_id,
                target_definition.id,
            )
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::OptionNotFound)?;

        tracing::info!(
            entities_retagged = remap.mutations.len(),
            "merged personal label into an existing team label"
        );

        self.publish_property_event(Self::property_option_deleted_event(
            &source_option,
            &source_definition.owner,
            user_id,
        ));
        self.publish_option_change_events(&remap.mutations, user_id);

        Ok(remap.option)
    }

    #[tracing::instrument(skip(self, access), fields(entity_id = %access.entity_id(), entity_type = ?access.entity_type()), err)]
    async fn get_entity_properties_with_definitions(
        &self,
        access: &ViewReceipt,
    ) -> Result<Vec<EntityPropertyWithDefinition>, PropertiesErr> {
        let subject = self.resolve_subject(access).await?;
        let mut properties = self
            .repository
            .get_entity_properties_with_definitions(
                access.entity_id(),
                subject.storage_entity_type,
                access.authenticated_user().map(|user| user.as_ref()),
            )
            .await
            .map_err(anyhow::Error::from)?;
        let visible = self
            .visible_definition_ids(
                access.auth(),
                &properties
                    .iter()
                    .map(|property| (property.definition.id, &property.definition.owner))
                    .collect::<Vec<_>>(),
            )
            .await?;
        let hide_company_deals = access.entity_type() == AccessEntityType::CrmCompany;
        properties.retain(|property| {
            visible.contains(&property.definition.id)
                && !(hide_company_deals && is_company_deal_property(&property.definition))
        });
        Ok(properties)
    }

    #[tracing::instrument(skip(self, access), fields(entity_id = %access.entity_id(), entity_type = ?access.entity_type()), err)]
    async fn get_entity_metadata_properties(
        &self,
        access: &ViewReceipt,
    ) -> Result<Option<Vec<EntityPropertyWithDefinition>>, PropertiesErr> {
        let subject = self.resolve_subject(access).await?;
        let entity_id = access.entity_id();
        let properties = match subject.storage_entity_type {
            entity_type @ (EntityType::Document | EntityType::Task) => self
                .repository
                .get_document_metadata(entity_id)
                .await
                .map_err(anyhow::Error::from)?
                .map(|meta| metadata::document_metadata_properties(meta, entity_type)),
            EntityType::Thread => {
                let Ok(thread_id) = Uuid::parse_str(entity_id) else {
                    tracing::error!(entity_id = %entity_id, "invalid thread UUID");
                    return Ok(None);
                };
                self.repository
                    .get_thread_metadata(thread_id)
                    .await
                    .map_err(anyhow::Error::from)?
                    .map(metadata::thread_metadata_properties)
            }
            EntityType::Project => self
                .repository
                .get_project_metadata(entity_id)
                .await
                .map_err(anyhow::Error::from)?
                .map(metadata::project_metadata_properties),
            entity_type => {
                tracing::debug!(
                    entity_type = ?entity_type,
                    "no metadata properties available for this entity type"
                );
                Some(Vec::new())
            }
        };

        Ok(properties)
    }

    #[tracing::instrument(skip(self, access, property_ids), fields(entity_count = access.len(), property_count = property_ids.len()), err)]
    async fn get_bulk_entity_properties(
        &self,
        access: &[ViewReceipt],
        property_ids: Vec<Uuid>,
    ) -> Result<HashMap<PropertyTargetKey, Vec<EntityPropertyWithDefinition>>, PropertiesErr> {
        let subjects = self.resolve_subjects(access).await?;
        let entity_refs = subjects
            .iter()
            .map(|subject| {
                EntityReference::new(
                    subject.canonical_key.entity_id.clone(),
                    subject.storage_entity_type,
                )
            })
            .collect::<Vec<_>>();

        // An empty property_ids means "fetch all properties"; otherwise only
        // the requested definitions are returned.
        // Options are attached for the viewer when every receipt is one
        // signed-in user's, as a request's are.
        let viewer = access
            .first()
            .and_then(|receipt| receipt.authenticated_user())
            .map(|user| user.as_ref())
            .filter(|viewer| {
                access.iter().all(|receipt| {
                    receipt.authenticated_user().map(|user| user.as_ref()) == Some(*viewer)
                })
            });
        let mut internal_result = if property_ids.is_empty() {
            self.repository
                .get_entity_properties_batch(entity_refs, viewer)
                .await
                .map_err(anyhow::Error::from)?
        } else {
            self.repository
                .get_entity_properties_batch_filtered(entity_refs, property_ids, None)
                .await
                .map_err(anyhow::Error::from)?
        };

        // Batch definition authorization across the page, once per principal.
        let definitions = internal_result
            .values()
            .flatten()
            .map(|property| (property.definition.id, &property.definition.owner))
            .collect::<Vec<_>>();
        let mut visible_by_viewer = HashMap::new();
        for receipt in access {
            let viewer = definition_viewer(receipt.auth());
            if let std::collections::hash_map::Entry::Vacant(entry) =
                visible_by_viewer.entry(viewer)
            {
                entry.insert(
                    self.visible_definition_ids(receipt.auth(), &definitions)
                        .await?,
                );
            }
        }

        // Return canonical keys while preserving the internal key only at the
        // repository boundary and the caller's definition scope on every row.
        let mut result = HashMap::with_capacity(subjects.len());
        for (subject, receipt) in subjects.into_iter().zip(access) {
            // One canonical row can serve several receipts. Intersect their
            // definition scopes instead of letting receipt order choose one.
            let storage_key = subject.storage_key();
            let properties = result
                .entry(subject.canonical_key)
                .or_insert_with(|| internal_result.remove(&storage_key).unwrap_or_default());
            let visible = visible_by_viewer.get(&definition_viewer(receipt.auth()));
            let hide_company_deals = receipt.entity_type() == AccessEntityType::CrmCompany;
            properties.retain(|property| {
                visible.is_some_and(|ids| ids.contains(&property.definition.id))
                    && !(hide_company_deals && is_company_deal_property(&property.definition))
            });
        }

        Ok(result)
    }

    #[tracing::instrument(skip(self, access), fields(entity_id = %access.entity_id(), entity_type = ?access.entity_type()), err)]
    async fn delete_entity_properties(&self, access: &EditReceipt) -> Result<(), PropertiesErr> {
        require_generic_property_target(access.entity_type())?;
        // Only lifecycle cleanup may clear an unknown set of definitions. A
        // viewer check followed by an unconditional delete could race a private
        // property being attached by another owner.
        if !matches!(access.auth(), EntityAccessAuth::Internal) {
            return Err(PropertiesErr::NotFound);
        }
        let subject = self.resolve_subject(access).await?;
        let entity_reference =
            EntityReference::new(access.entity_id().to_string(), subject.storage_entity_type);
        let reciprocal = self
            .repository
            .delete_entity_properties(&entity_reference)
            .await
            .map_err(anyhow::Error::from)?;

        for change in reciprocal {
            self.publish_property_event(Self::entity_property_updated_event(
                &change.property,
                &change.value,
                &change.previous_value,
                access,
                None,
                None,
            ));
        }

        let PublishedEventActors {
            actor,
            on_behalf_of,
            actor_user_id,
        } = published_event_actors(access);
        self.publish_property_event(PropertyMacroEvent::entity_properties_cleared(
            EntityPropertiesClearedMetadata {
                entity_id: access.entity_id().to_string(),
                entity_type: subject.storage_entity_type,
                actor_user_id,
                actor,
                on_behalf_of,
            },
        ));

        Ok(())
    }

    #[tracing::instrument(skip(self), fields(entity_property_id = %entity_property_id), err)]
    async fn lookup_entity_property(
        &self,
        entity_property_id: Uuid,
    ) -> Result<Option<PropertyTargetKey>, PropertiesErr> {
        Ok(self
            .repository
            .lookup_entity_property(entity_property_id)
            .await
            .map_err(anyhow::Error::from)?
            .map(|property| PropertyTargetKey {
                entity_id: property.entity_id,
                entity_type: super::model::canonical_entity_type(property.entity_type),
            }))
    }

    #[tracing::instrument(skip(self, access), fields(entity_property_id = %entity_property_id, entity_id = %access.entity_id()), err)]
    async fn delete_entity_property(
        &self,
        access: &EditReceipt,
        entity_property_id: Uuid,
    ) -> Result<(), PropertiesErr> {
        require_generic_property_target(access.entity_type())?;
        let property_info = self
            .repository
            .lookup_entity_property(entity_property_id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::EntityPropertyNotFound)?;
        reject_derived_property(property_info.property_definition_id)?;
        let subject = self.resolve_subject(access).await?;

        // The receipt must prove access to the canonical entity this property
        // is attached to. A stored Task assignment belongs to a Document
        // receipt after subtype resolution.
        if property_info.entity_id != access.entity_id()
            || property_info.entity_type != subject.storage_entity_type
        {
            tracing::warn!(
                receipt_entity_id = %access.entity_id(),
                property_entity_id = %property_info.entity_id,
                "receipt entity does not match the entity the property is attached to"
            );
            return Err(PropertiesErr::PermissionDenied);
        }

        self.check_value_removal(
            access.auth(),
            property_info.property_definition_id,
            property_info.entity_type,
        )
        .await?;

        // Check if this property is required for the entity type (e.g., Task properties)
        if SystemPropertyKey::is_required_for_entity(
            property_info.property_definition_id,
            property_info.entity_type,
        ) {
            tracing::warn!(
                entity_type = ?property_info.entity_type,
                property_definition_id = %property_info.property_definition_id,
                "attempted to remove required property"
            );
            return Err(PropertiesErr::RequiredProperty);
        }

        self.repository
            .delete_entity_property(entity_property_id)
            .await
            .map_err(anyhow::Error::from)?;

        tracing::info!("successfully removed entity property");

        let PublishedEventActors {
            actor,
            on_behalf_of,
            actor_user_id,
        } = published_event_actors(access);
        self.publish_property_event(PropertyMacroEvent::entity_property_deleted(
            EntityPropertyDeletedMetadata {
                entity_property_id,
                entity_id: property_info.entity_id,
                entity_type: property_info.entity_type,
                property_definition_id: property_info.property_definition_id,
                actor_user_id,
                actor,
                on_behalf_of,
            },
        ));

        Ok(())
    }
}

/// The built-in property that owns `name`, spelled as that property spells it.
///
/// Built-in names are reserved for user and team definitions, and the
/// database's `check_property_name_not_system` trigger refuses them with a
/// bare exception. This compares the way that trigger does (the whole name,
/// ignoring case), so the caller hears why before the insert is tried.
fn built_in_property_named(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase();
    SystemPropertyKey::all_system_property_keys()
        .iter()
        .filter_map(|id| SystemPropertyKey::from_uuid(*id))
        .map(|key| key.display_name())
        .find(|built_in| built_in.to_lowercase() == name)
}

/// Validate the color rules for a property option: colors are only supported
/// on tag options (as hex strings), and tag options must end up with a color.
/// `provided_color` is the color supplied in the request; `effective_color` is
/// the color the option would have after the operation.
fn validate_option_color(
    data_type: &DataType,
    provided_color: Option<&str>,
    effective_color: Option<&str>,
) -> Result<(), PropertiesErr> {
    if provided_color.is_some() && *data_type != DataType::Tag {
        return Err(PropertiesErr::Validation(
            "color is only supported on tag options".to_string(),
        ));
    }
    if let Some(color) = provided_color
        && !is_valid_hex_color(color)
    {
        return Err(PropertiesErr::Validation(
            "color must be a hex string like #RRGGBB".to_string(),
        ));
    }
    if *data_type == DataType::Tag && effective_color.is_none() {
        return Err(PropertiesErr::Validation(
            "tag options require a color".to_string(),
        ));
    }
    Ok(())
}

/// Build a [`PropertyOption`] for creation. IDs and timestamps are placeholders
/// replaced by the database on insert.
fn build_property_option(display_order: i32, value: PropertyOptionValue) -> PropertyOption {
    PropertyOption {
        id: Uuid::nil(),                     // Temporary ID, will be replaced by DB
        property_definition_id: Uuid::nil(), // Temporary ID, will be replaced by DB
        display_order,
        value,
        color: None,
        group: None,
        owner: None,
        source_option_id: None,
        archived: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}
