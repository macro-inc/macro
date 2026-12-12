//! Service trait for properties.
//!
//! Access control is represented in the method types: every entity-scoped
//! method takes a [`ViewReceipt`] or [`EditReceipt`] proving the caller's
//! access, and owner-scoped methods take the caller's identity plus their
//! team-membership receipt. User-facing callers mint receipts through the
//! entity access service at the inbound edge; internal (machine) callers mint
//! via [`EntityAccessReceipt::dangerously_assert_internal_user`], which makes
//! unchecked paths explicit and greppable.

use std::collections::HashMap;

use entity_access_core::models::{EntityAccessReceipt, MemberTeamRole};
use macro_user_id::user_id::MacroUserIdStr;
use properties_types::EntityType;
use properties_types::api::requests::SetPropertyValue;
use properties_types::api::{
    AddPropertyOptionRequest, CreatePropertyDefinitionRequest, UpdatePropertyOptionRequest,
};
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use properties_types::service::property_change_source::PropertyChangeSource;
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions;
use properties_types::service::property_option::PropertyOption;
use properties_types::service::property_value::PropertyValue;
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

use super::error::PropertiesErr;
use super::model::{
    EditReceipt, EntityOptionUpdateOutcome, EntityPropertyInfo, EntityPropertyOptionSelection,
    EntityPropertyOptionUpdate, PropertyOptionReplacePlan, PropertyTargetKey, TagScope, TagSet,
    ViewReceipt,
};

/// The caller's team-membership proof, used to scope definition/option/tag
/// operations to the team the caller actually belongs to.
pub type TeamReceipt = EntityAccessReceipt<MemberTeamRole>;

/// The team id a team receipt proves membership of, if any.
pub fn team_id_from_receipt(team: Option<&TeamReceipt>) -> Option<Uuid> {
    team.and_then(|receipt| Uuid::parse_str(&receipt.entity().entity_id).ok())
}

/// Service trait for property operations.
pub trait PropertiesService: Send + Sync + 'static {
    /// Get all properties attached to an entity, with definitions, values, and
    /// options. Only definitions visible to the receipt's principal are returned.
    fn get_entity_properties(
        &self,
        access: &ViewReceipt,
    ) -> impl Future<Output = Result<Vec<EntityPropertyInfo>, PropertiesErr>> + Send;

    /// Get the tag sets visible to a caller — their personal set plus their
    /// teams' sets — with options attached.
    fn list_caller_tag_sets(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Vec<PropertyDefinitionWithOptions>, PropertiesErr>> + Send;

    /// Get a property value for an entity by property definition ID.
    /// Returns `None` if the property is not attached to the entity.
    fn get_property_value(
        &self,
        access: &ViewReceipt,
        property_definition_id: Uuid,
    ) -> impl Future<Output = Result<Option<PropertyValue>, PropertiesErr>> + Send;

    /// Get only the requested stored values for one authorized entity, keyed by
    /// definition ID. Missing or unset values are omitted; empty IDs return empty.
    fn get_property_values(
        &self,
        access: &ViewReceipt,
        property_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, PropertyValue>, PropertiesErr>> + Send;

    /// Get a system property value for an entity.
    /// Returns `None` if the property is not attached to the entity.
    fn get_system_property_value(
        &self,
        access: &ViewReceipt,
        property_key: SystemPropertyKey,
    ) -> impl Future<Output = Result<Option<PropertyValue>, PropertiesErr>> + Send;

    /// Set or update a property value for an entity, or attach a property without a value.
    /// Returns the canonical property assignment, definition, and persisted value.
    /// Validates property options if the value contains select options.
    /// Linking Parent Task / Subtasks additionally requires edit access to the
    /// referenced tasks.
    fn set_entity_property(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
    ) -> impl Future<Output = Result<EntityPropertyWithDefinition, PropertiesErr>> + Send;

    /// [`Self::set_entity_property`] that records the outside event behind the
    /// change on the published `entity_property.updated`.
    fn set_entity_property_with_source(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
        source: Option<PropertyChangeSource>,
    ) -> impl Future<Output = Result<EntityPropertyWithDefinition, PropertiesErr>> + Send;

    /// Deprecated with `system_properties_core::legacy_status_write`: the
    /// option of the task's catalog a writer means by a Status name, matched
    /// case-insensitively against the catalog's active options (built-in
    /// copies, Backlog, Duplicate and custom statuses), then the system
    /// options. [`PropertiesErr::Validation`] when nothing has the name.
    fn catalog_status_option_by_name(
        &self,
        access: &EditReceipt,
        source: Option<&PropertyChangeSource>,
        name: &str,
    ) -> impl Future<Output = Result<Uuid, PropertiesErr>> + Send;

    /// Set one assignment and retain the exact reciprocal endpoints from its transaction.
    fn set_entity_property_with_effects(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        value: Option<SetPropertyValue>,
        source: Option<PropertyChangeSource>,
    ) -> impl Future<Output = Result<super::model::EntityPropertyMutation, PropertiesErr>> + Send;

    /// Update a viewable blocker after authorizing Edit on each changed blocked task.
    /// Other property setters retain their Edit-only primary capability.
    fn set_task_blocking_with_effects(
        &self,
        access: &ViewReceipt,
        value: Option<SetPropertyValue>,
        source: Option<PropertyChangeSource>,
    ) -> impl Future<Output = Result<super::model::EntityPropertyMutation, PropertiesErr>> + Send;

    /// Apply a dependency delta without replacing concurrent unrelated edges.
    fn apply_task_dependency_delta(
        &self,
        access: &ViewReceipt,
        primary_edit: Option<&EditReceipt>,
        property_definition_id: Uuid,
        delta: super::model::TaskDependencyDelta,
        source: Option<PropertyChangeSource>,
    ) -> impl Future<Output = Result<super::model::EntityPropertyMutation, PropertiesErr>> + Send;

    /// Refuse, before a task or project exists, Assignees its creator
    /// couldn't then set on it: more than one agent, or an agent `acting_user`
    /// can't use (none when a bot creates for a team or channel). Lets
    /// creation fail with the reason instead of creating the entity without
    /// its assignees.
    fn check_new_entity_assignees(
        &self,
        acting_user: Option<&MacroUserIdStr<'static>>,
        entity_type: EntityType,
        value: &SetPropertyValue,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;

    /// Attach a property without a value only where the entity lacks it,
    /// after the same checks as [`Self::set_entity_property`]. A value
    /// already stored is kept and nothing is published: no value changes,
    /// and an update without a value would read as a clear.
    fn attach_entity_property(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;

    /// Give a newly added task the project's agent, unless the task already
    /// has an agent: then it keeps its own. Existing assignees and concurrent
    /// edits are preserved, and a project holding several agents (saved before
    /// the one-agent rule) passes on the last listed. Both capabilities must
    /// belong to the same actor. Publishes the assignment with the task's attribution.
    /// The caller verifies the task's current project membership.
    /// Documents that are no longer tasks are ignored.
    fn inherit_project_agent_assignees(
        &self,
        project: &ViewReceipt,
        task: &EditReceipt,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;

    /// Add one option to a multi-select entity property value atomically.
    /// Attaches the property if needed and dedupes. Validates the option belongs
    /// to the (multi-select) property. Prefer this over `set_entity_property`
    /// for add/remove of a single option: it composes with concurrent changes
    /// instead of clobbering them.
    fn add_entity_property_option(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;

    /// Remove one option from a multi-select entity property value atomically.
    /// A no-op if absent.
    fn remove_entity_property_option(
        &self,
        access: &EditReceipt,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;

    /// Get a single property definition by ID, readable by the caller (their own,
    /// their team's, or a system property). Returns [`PropertiesErr::NotFound`] if
    /// the definition doesn't exist or isn't visible to the caller.
    fn get_property_definition(
        &self,
        property_definition_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> impl Future<Output = Result<PropertyDefinition, PropertiesErr>> + Send;

    /// Apply a complete tag-picker selection across one or more of an entity's
    /// multi-select properties in a single transaction, returning each
    /// property's final option ids for cache reconciliation.
    ///
    /// Each property change is a delta (options to add / remove) so the whole
    /// selection composes with concurrent edits under a per-row lock rather than
    /// clobbering them. Validates that every added option belongs to its
    /// (multi-select) property before any write; the persistence is
    /// all-or-nothing, so a failure on any property rolls back the whole batch.
    /// Task dependency IDs are rejected; use the dedicated task dependency delta.
    fn bulk_update_entity_property_options(
        &self,
        access: &EditReceipt,
        updates: Vec<EntityPropertyOptionUpdate>,
    ) -> impl Future<Output = Result<Vec<EntityPropertyOptionSelection>, PropertiesErr>> + Send;

    /// Apply one shared option delta to several entities at once, returning a
    /// per-entity outcome aligned to `access` (same length and order).
    ///
    /// The shared delta (`add_option_ids` / `remove_option_ids` on one
    /// multi-select `property_definition_id`) is validated once up front; a bad
    /// property or option fails the whole call. Task dependency IDs are rejected
    /// even for an empty entity list. Each entity is then updated in
    /// its own transaction, so the batch is best-effort: an entity whose type
    /// does not accept the property, or whose write fails, is reported as
    /// [`EntityOptionUpdateOutcome::Failed`] without aborting the rest. Callers
    /// mint one [`EditReceipt`] per entity at the edge and pass only the
    /// entities the caller may edit; entities the caller cannot edit are handled
    /// there, not here.
    fn bulk_update_entities_property_options(
        &self,
        access: &[EditReceipt],
        property_definition_id: Uuid,
        add_option_ids: Vec<Uuid>,
        remove_option_ids: Vec<Uuid>,
    ) -> impl Future<Output = Result<Vec<EntityOptionUpdateOutcome>, PropertiesErr>> + Send;

    /// List property definitions owned by the given team and/or user, sorted by
    /// display name. Set `include_system` to true to also include system properties.
    /// When `for_entity_type` is provided, definitions that cannot be attached to
    /// that entity type are excluded.
    fn list_property_definitions(
        &self,
        team: Option<&TeamReceipt>,
        user_id: Option<&MacroUserIdStr<'_>>,
        include_system: bool,
        for_entity_type: Option<EntityType>,
    ) -> impl Future<Output = Result<Vec<PropertyDefinition>, PropertiesErr>> + Send;

    /// Same as [`Self::list_property_definitions`], but including each definition's
    /// select options.
    fn list_property_definitions_with_options(
        &self,
        team: Option<&TeamReceipt>,
        user_id: Option<&MacroUserIdStr<'_>>,
        include_system: bool,
        for_entity_type: Option<EntityType>,
    ) -> impl Future<Output = Result<Vec<PropertyDefinitionWithOptions>, PropertiesErr>> + Send;

    /// Create a property definition owned by the caller (their user property,
    /// or their team's when the request has team scope). Fails with
    /// [`PropertiesErr::TeamMembershipRequired`] for team scope without a team.
    /// Validates the request and creates any select options atomically.
    fn create_property_definition(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        request: &CreatePropertyDefinitionRequest,
    ) -> impl Future<Output = Result<PropertyDefinition, PropertiesErr>> + Send;

    /// Delete a property definition owned by the caller.
    ///
    /// Fails with [`PropertiesErr::NotFound`] if the definition doesn't exist or
    /// isn't owned by the caller (their user property or a property of their team),
    /// and with [`PropertiesErr::SystemPropertyNotModifiable`] for system properties.
    fn delete_property_definition(
        &self,
        property_definition_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;

    /// Get all options for a property definition readable by the caller (for dropdowns).
    /// Options owned by a user or team are limited to the caller and its team (for
    /// Status, the system catalog plus the caller's catalogs).
    fn get_property_options(
        &self,
        property_definition_id: Uuid,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> impl Future<Output = Result<Vec<PropertyOption>, PropertiesErr>> + Send;

    /// Batch options for requested definitions readable by the caller.
    /// Missing or inaccessible definitions are omitted, including their options.
    fn get_property_options_batch(
        &self,
        property_definition_ids: &[Uuid],
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> impl Future<Output = Result<HashMap<Uuid, Vec<PropertyOption>>, PropertiesErr>> + Send;

    /// Add a new option to a select property owned by the caller.
    /// Validates the request against the property's data type, including the
    /// tag color rules.
    fn add_property_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        request: &AddPropertyOptionRequest,
    ) -> impl Future<Output = Result<PropertyOption, PropertiesErr>> + Send;

    /// Add an option under an id the client minted, so a retried request
    /// answers with the option the first attempt created instead of adding
    /// another. An id held by any other option is refused.
    fn add_property_option_with_id(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        option_id: Uuid,
        request: &AddPropertyOptionRequest,
    ) -> impl Future<Output = Result<PropertyOption, PropertiesErr>> + Send;

    /// Get or create an option by exact value on a property owned by the caller.
    /// Preserves existing option metadata and tolerates concurrent creation.
    fn get_or_create_property_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        request: &AddPropertyOptionRequest,
    ) -> impl Future<Output = Result<PropertyOption, PropertiesErr>> + Send;

    /// Update a property option in place (rename / recolor / reorder) on a
    /// property owned by the caller. The option id is preserved, so the change
    /// is reflected on every entity that references it.
    fn update_property_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        option_id: Uuid,
        request: &UpdatePropertyOptionRequest,
    ) -> impl Future<Output = Result<PropertyOption, PropertiesErr>> + Send;

    /// Apply a whole-set option change on a `SelectString` property owned by
    /// the caller, in one transaction. Fails with
    /// [`PropertiesErr::OptionNotFound`] when a deleted or rewritten option is
    /// not on the definition and [`PropertiesErr::DuplicateOptionValue`] when
    /// two options would share a value; neither partially applies.
    fn replace_property_options(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        plan: PropertyOptionReplacePlan,
    ) -> impl Future<Output = Result<Vec<PropertyOption>, PropertiesErr>> + Send;

    /// Delete a property option on a property owned by the caller, stripping
    /// its id from every entity value that references it.
    fn delete_property_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        property_definition_id: Uuid,
        option_id: Uuid,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;

    /// List the caller's tag sets: their personal set, plus their team's set
    /// when on a team. Pure read - a scope with no provisioned definition yet
    /// returns an empty set.
    fn list_tag_sets(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
    ) -> impl Future<Output = Result<Vec<TagSet>, PropertiesErr>> + Send;

    /// Provision (get-or-create) the caller's tag set for the scope and return
    /// it. Fails with [`PropertiesErr::TeamMembershipRequired`] for team scope
    /// without a team.
    fn ensure_tag_set(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        scope: TagScope,
    ) -> impl Future<Output = Result<TagSet, PropertiesErr>> + Send;

    /// Share one of the caller's personal labels with their team by moving it
    /// into the team tag set, provisioning that set if the team has none yet.
    ///
    /// The option id survives the move, so every entity already carrying the
    /// label keeps resolving to it. Fails with
    /// [`PropertiesErr::ConflictingTeamLabel`] when the team already has a label
    /// of that name (trimmed, case-insensitive), carrying that label so the
    /// caller can offer [`Self::merge_tag_option`] instead. Requires the option
    /// to be a label in the caller's own tag set and the caller to be on a team.
    fn promote_tag_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        option_id: Uuid,
    ) -> impl Future<Output = Result<PropertyOption, PropertiesErr>> + Send;

    /// Replace one of the caller's personal labels with an existing team label:
    /// every entity carrying the personal label is retagged with the team label
    /// (deduped if it already has both), then the personal label is deleted.
    ///
    /// The team label's name and color win. Requires the source option to be a
    /// label in the caller's own tag set and the target to be a label in their
    /// team's tag set.
    fn merge_tag_option(
        &self,
        user_id: &MacroUserIdStr<'_>,
        team: Option<&TeamReceipt>,
        option_id: Uuid,
        target_option_id: Uuid,
    ) -> impl Future<Output = Result<PropertyOption, PropertiesErr>> + Send;

    /// Get an entity's stored properties with definitions, values, and options,
    /// sorted by display name. Definitions the caller cannot read and their
    /// values are omitted. Does not include computed metadata properties
    /// (see [`Self::get_entity_metadata_properties`]).
    fn get_entity_properties_with_definitions(
        &self,
        access: &ViewReceipt,
    ) -> impl Future<Output = Result<Vec<EntityPropertyWithDefinition>, PropertiesErr>> + Send;

    /// Get an entity's read-only metadata properties, computed on-the-fly from
    /// the entity itself (name, owner, timestamps, ...).
    /// Returns `None` when the entity doesn't exist (or the id is malformed);
    /// entity types without metadata yield `Some(vec![])`.
    fn get_entity_metadata_properties(
        &self,
        access: &ViewReceipt,
    ) -> impl Future<Output = Result<Option<Vec<EntityPropertyWithDefinition>>, PropertiesErr>> + Send;

    /// Get properties for multiple entities, keyed by entity id and type.
    /// An empty `property_ids` fetches all properties for the given entities;
    /// otherwise only the requested definitions are returned. Definition
    /// visibility is checked separately for each receipt's principal; duplicate
    /// canonical targets return the intersection of their readable definitions.
    fn get_bulk_entity_properties(
        &self,
        access: &[ViewReceipt],
        property_ids: Vec<Uuid>,
    ) -> impl Future<
        Output = Result<
            HashMap<PropertyTargetKey, Vec<EntityPropertyWithDefinition>>,
            PropertiesErr,
        >,
    > + Send;

    /// Delete all properties attached to an entity during internal cleanup.
    /// Viewer edits must remove individual definitions they can access.
    fn delete_entity_properties(
        &self,
        access: &EditReceipt,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;

    /// Look up an entity property by its ID, returning the entity it is
    /// attached to so the caller can mint an edit receipt for
    /// [`Self::delete_entity_property`]. Returns `None` if it doesn't exist.
    fn lookup_entity_property(
        &self,
        entity_property_id: Uuid,
    ) -> impl Future<Output = Result<Option<PropertyTargetKey>, PropertiesErr>> + Send;

    /// Delete a single entity property by its ID. The receipt must be for the
    /// entity the property is attached to. Fails when the property doesn't
    /// exist, is required for the entity type, or the receipt is for a
    /// different entity.
    fn delete_entity_property(
        &self,
        access: &EditReceipt,
        entity_property_id: Uuid,
    ) -> impl Future<Output = Result<(), PropertiesErr>> + Send;
}
