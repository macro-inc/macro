//! Sharing a routine as a template that other people activate as their own
//! routine. A routine runs as its owner, so it is never shared itself: its
//! owner publishes a snapshot whose references are marked as variables, and
//! each person who activates it gets an ordinary routine of their own that
//! points back at the template.

use std::sync::Arc;

use anyhow::Result;
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use entity_access::domain::models::{EditAccessLevel, EntityAccessReceipt, OwnerAccessLevel};
use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use model_entity::EntityAppearance;
use model_owner::{CreationPrincipal, Owner};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

use super::event_trigger::ActionTrigger;
use super::models::{
    ActionConfiguration, ActionConfigurationUpdate, ActionPolicyError, Requester, ScheduledAction,
};
use super::nul_characters::holds_nul;
use super::ports::{
    RoutineTemplateRepo, RoutineTemplateService, ScheduledActionService, TemplateUpdateObserver,
    TemplateUpdated,
};

#[cfg(test)]
pub(crate) mod test;

/// Longest description a template can carry, as for a routine.
pub use super::models::MAX_DESCRIPTION_CHARS;
/// Most variables a template can mark.
pub const MAX_VARIABLES: usize = 100;
/// PostHog rollout shared with the web app; missing or failed evaluations stay off.
pub const ROUTINE_SHARING_FLAG: &str = "enable-routine-sharing";

/// How a variable is filled when someone activates the template.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VariableFill {
    /// Replaced by the person activating it, such as the author's own
    /// mention or the schedule's time zone.
    Activator,
    /// The same item for everyone. Kept when the activator can open it.
    Shared,
    /// Each person chooses their own. Left out unless they replace it.
    Choice,
}

/// A user-specific part of a shared routine.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateVariable {
    /// A person mentioned in the instructions, by their user ID.
    User {
        id: String,
        label: String,
        fill: VariableFill,
    },
    /// A document, channel or other item mentioned in the instructions.
    Item {
        id: String,
        /// The mention's block name, such as `channel` or `md`.
        block_name: String,
        label: String,
        fill: VariableFill,
    },
    /// The time zone of the routine's schedules.
    TimeZone {
        #[schema(value_type = String)]
        timezone: Tz,
        fill: VariableFill,
    },
}

/// What the owner supplies when sharing; the rest is snapshotted from the routine.
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ShareRoutineTemplate {
    pub description: String,
    pub variables: Vec<TemplateVariable>,
}

/// A shared routine's snapshot, readable by signed-in users with sharing enabled.
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct RoutineTemplate {
    /// The routine it was shared from.
    #[schema(value_type = String, format = Uuid)]
    pub id: Uuid,
    /// Who shared it: the source routine's owner.
    #[schema(value_type = String)]
    pub author: Owner,
    pub name: String,
    pub description: String,
    pub trigger: ActionTrigger,
    #[schema(value_type = routine_program::RoutineTask)]
    pub task: Value,
    pub variables: Vec<TemplateVariable>,
    pub appearance: EntityAppearance,
    /// Starts at 1 and goes up by one each time its author republishes a
    /// changed name, description, trigger or work. Variables and appearance
    /// alone don't change it.
    pub version: i64,
    /// Routines activated from this template, including stopped ones.
    pub active_count: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The snapshot written when an owner shares or re-shares a routine.
#[derive(Debug, Clone)]
pub struct TemplateSnapshot {
    pub action_id: Uuid,
    pub name: String,
    pub description: String,
    pub trigger: ActionTrigger,
    pub task: Value,
    pub variables: Vec<TemplateVariable>,
    pub appearance: EntityAppearance,
}

/// A stored template after an upsert, and whether the upsert gave it a new
/// version: a republish whose snapshot changed. A first share is version 1
/// and not a change.
#[derive(Debug, Clone)]
pub struct PublishedTemplate {
    pub template: RoutineTemplate,
    pub version_changed: bool,
}

/// Which template versions a routine activated from a template has seen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TemplateVersions {
    /// The version it was activated from or last accepted; `None` on
    /// routines activated before versions existed, which means 1.
    pub accepted: Option<i64>,
    /// The latest version its owner chose to ignore.
    pub ignored: Option<i64>,
}

impl TemplateVersions {
    /// Whether `version` is newer than everything the owner accepted or ignored.
    pub fn offers(&self, version: i64) -> bool {
        version > self.accepted.unwrap_or(1).max(self.ignored.unwrap_or(0))
    }
}

/// A newer version of the template a routine was activated from, for its
/// owner to accept or ignore.
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct RoutineTemplateUpdate {
    /// The template as it is now; its `version` is the update's.
    pub template: RoutineTemplate,
    /// The version the routine was activated from or last accepted; null on
    /// routines activated before versions existed, which means 1.
    pub accepted_version: Option<i64>,
    /// The latest version the owner ignored, if any.
    pub ignored_version: Option<i64>,
    /// The template as it was at the version the routine last took
    /// (`accepted_version`, or 1), to compare with. Its variables and
    /// appearance are the current ones. Null when that version's snapshot
    /// wasn't kept, as for templates shared before versions were.
    pub previous: Option<RoutineTemplate>,
}

/// Ignore a template update until the template's next version.
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IgnoreTemplateUpdate {
    /// The template version being ignored.
    pub version: i64,
}

/// Accept a template update by saving the routine as the owner edited it.
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AcceptTemplateUpdate {
    /// The template version being accepted.
    pub version: i64,
    /// The routine's new configuration, saved as an ordinary edit.
    pub routine: ActionConfigurationUpdate,
}

/// A routine activated from a template, as told about the template's updates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerivedRoutine {
    pub id: Uuid,
    pub name: String,
    pub owner: Owner,
}

/// Most routines told about one template update. Routines past it still see
/// the update on their page.
pub const MAX_UPDATE_NOTIFICATIONS: usize = 1000;

/// Rejected template input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TemplateInputError {
    #[error("a template description can be at most 1000 characters")]
    DescriptionTooLong,
    #[error("a template can have at most 100 variables")]
    TooManyVariables,
    #[error(
        "a routine another routine started with its own inputs can't be shared; share the routine that defines it"
    )]
    StartedWithInputs,
    #[error(
        "a template's description and variables can't contain a NUL character (U+0000): \
         remove it"
    )]
    NulCharacter,
    #[error("the template has no such version")]
    UnknownVersion,
}

impl ShareRoutineTemplate {
    fn into_snapshot(self, action: &ScheduledAction, action_id: Uuid) -> Result<TemplateSnapshot> {
        if self.description.chars().count() > MAX_DESCRIPTION_CHARS {
            return Err(TemplateInputError::DescriptionTooLong.into());
        }
        if self.variables.len() > MAX_VARIABLES {
            return Err(TemplateInputError::TooManyVariables.into());
        }
        // Its inputs are the values one spawn gave it (a thread, a person),
        // which mean nothing to anyone else and no variable can replace.
        if action
            .task
            .get("inputs")
            .and_then(Value::as_array)
            .is_some_and(|inputs| !inputs.is_empty())
        {
            return Err(TemplateInputError::StartedWithInputs.into());
        }
        // The store can't hold one (`nul_characters`).
        if self.description.contains('\0')
            || serde_json::to_value(&self.variables).is_ok_and(|variables| holds_nul(&variables))
        {
            return Err(TemplateInputError::NulCharacter.into());
        }
        // Writing as its owner is the owner's choice alone; whoever activates
        // the template starts attributed to the agent and opts in themselves.
        let mut task = action.task.clone();
        if let Value::Object(fields) = &mut task {
            fields.remove("dangerously_operate_as_user");
        }
        Ok(TemplateSnapshot {
            action_id,
            name: action.name.clone(),
            description: self.description.trim().to_owned(),
            // The owner's inboxes and email labels are theirs alone: whoever
            // activates the template watches every inbox and any label of
            // their own, and can narrow them.
            trigger: action.trigger.without_owners_mail(),
            task,
            variables: self.variables,
            appearance: action.appearance.clone(),
        })
    }
}

pub struct RoutineTemplateServiceImpl<Actions, Templates, Flags> {
    actions: Arc<Actions>,
    templates: Arc<Templates>,
    flags: Option<Flags>,
    updates: Arc<dyn TemplateUpdateObserver>,
}

impl<Actions, Templates, Flags: FeatureFlags>
    RoutineTemplateServiceImpl<Actions, Templates, Flags>
{
    pub fn new(actions: Arc<Actions>, templates: Arc<Templates>, flags: Option<Flags>) -> Self {
        Self {
            actions,
            templates,
            flags,
            updates: Arc::new(()),
        }
    }

    /// Tell `updates` about each republish that gives a template a new version.
    pub fn with_update_observer(mut self, updates: Arc<dyn TemplateUpdateObserver>) -> Self {
        self.updates = updates;
        self
    }

    #[tracing::instrument(name = "routine.sharing_flag", err, skip_all)]
    async fn require_sharing(&self, user: Option<&MacroUserIdStr<'_>>) -> Result<()> {
        let (Some(flags), Some(user)) = (&self.flags, user) else {
            anyhow::bail!(ActionPolicyError::NotFound);
        };
        let enabled = flags
            .load(user)
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    ?error,
                    "feature flags unavailable; routine sharing stays off"
                );
            })
            .is_ok_and(|snapshot| snapshot.is_enabled(ROUTINE_SHARING_FLAG));
        if !enabled {
            anyhow::bail!(ActionPolicyError::NotFound);
        }
        Ok(())
    }
}

impl<Actions: ScheduledActionService, Templates, Flags>
    RoutineTemplateServiceImpl<Actions, Templates, Flags>
{
    /// The routine behind an owner receipt, while the receipt's user still owns it.
    async fn owned_action(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(Uuid, ScheduledAction)> {
        let action = self.actions.get_action(receipt).await?;
        let Some(id) = action.id else {
            anyhow::bail!("stored scheduled action has no id");
        };
        Ok((id, action))
    }
}

impl<Actions, Templates, Flags> RoutineTemplateServiceImpl<Actions, Templates, Flags>
where
    Actions: ScheduledActionService,
    Templates: RoutineTemplateRepo,
{
    /// The routine behind an owner receipt, and the template it was
    /// activated from while that template is still shared.
    async fn routine_template(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(Uuid, Option<RoutineTemplate>)> {
        let (id, action) = self.owned_action(receipt).await?;
        let template = match action.template_id {
            Some(template_id) => self.templates.get_template(&template_id).await?,
            None => None,
        };
        Ok((id, template))
    }

    /// The routine and its template for accepting or ignoring `version`: one
    /// of the template's versions, up to its current one.
    async fn update_target(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        version: i64,
    ) -> Result<(Uuid, RoutineTemplate)> {
        let (id, template) = self.routine_template(receipt).await?;
        let template = template.ok_or(ActionPolicyError::NotFound)?;
        let span = tracing::Span::current();
        span.record("template_id", tracing::field::display(template.id));
        if !(1..=template.version).contains(&version) {
            anyhow::bail!(TemplateInputError::UnknownVersion);
        }
        Ok((id, template))
    }

    /// Tell the owner of each routine activated from `template` that it has a
    /// new version. Failures are logged: publishing never fails over them.
    #[tracing::instrument(
        name = "routine.template.publish_fanout",
        skip_all,
        fields(
            template_id = %template.id,
            version = template.version,
            recipients = tracing::field::Empty,
            truncated = tracing::field::Empty,
        )
    )]
    async fn publish_update(&self, template: &RoutineTemplate) {
        let routines = match self
            .templates
            .derived_routines(&template.id, MAX_UPDATE_NOTIFICATIONS + 1)
            .await
        {
            Ok(routines) => routines,
            Err(error) => {
                tracing::warn!(
                    ?error,
                    "could not list the routines activated from a template; none are told about its update"
                );
                return;
            }
        };
        let truncated = routines.len() > MAX_UPDATE_NOTIFICATIONS;
        let routines: Vec<DerivedRoutine> = routines
            .into_iter()
            .take(MAX_UPDATE_NOTIFICATIONS)
            .collect();
        let span = tracing::Span::current();
        span.record("recipients", routines.len());
        span.record("truncated", truncated);
        if truncated {
            tracing::warn!(
                notified = routines.len(),
                "a template update has more routines than are notified; the rest see it on their page"
            );
        }
        if routines.is_empty() {
            return;
        }
        self.updates.template_updated(TemplateUpdated {
            template_id: template.id,
            template_name: template.name.clone(),
            version: template.version,
            routines,
        });
    }
}

impl<Actions, Templates, Flags> RoutineTemplateService
    for RoutineTemplateServiceImpl<Actions, Templates, Flags>
where
    Actions: ScheduledActionService,
    Templates: RoutineTemplateRepo,
    Flags: FeatureFlags + 'static,
{
    #[tracing::instrument(err, skip_all, fields(action_id = %receipt.entity().entity_id, variables = input.variables.len()))]
    async fn share_template(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        input: ShareRoutineTemplate,
    ) -> Result<RoutineTemplate> {
        self.require_sharing(receipt.acting_user_id()).await?;
        let (id, action) = self.owned_action(&receipt).await?;
        action.owner_user()?;
        let snapshot = input.into_snapshot(&action, id)?;
        let published = self.templates.upsert_template(snapshot).await?;
        if published.version_changed {
            self.publish_update(&published.template).await;
        }
        Ok(published.template)
    }

    #[tracing::instrument(err, skip_all, fields(action_id = %receipt.entity().entity_id))]
    async fn unshare_template(&self, receipt: EntityAccessReceipt<OwnerAccessLevel>) -> Result<()> {
        let (id, _) = self.owned_action(&receipt).await?;
        self.templates.delete_template(&id).await
    }

    #[tracing::instrument(err, skip_all, fields(template_id = %id))]
    async fn get_template(&self, user: &MacroUserIdStr<'_>, id: Uuid) -> Result<RoutineTemplate> {
        self.require_sharing(Some(user)).await?;
        self.templates
            .get_template(&id)
            .await?
            .ok_or_else(|| ActionPolicyError::NotFound.into())
    }

    #[tracing::instrument(err, skip_all, fields(template_id = %template_id))]
    async fn activate_template(
        &self,
        principal: &CreationPrincipal,
        template_id: Uuid,
        input: ActionConfiguration,
        version: Option<i64>,
        requester: Requester,
    ) -> Result<ScheduledAction> {
        self.require_sharing(principal.user()).await?;
        let template = self
            .templates
            .get_template(&template_id)
            .await?
            .ok_or(ActionPolicyError::NotFound)?;
        // The version the activator's page was built from: a republish while
        // it was open must not count as taken, so its update is still offered.
        let version = match version {
            Some(version) if !(1..=template.version).contains(&version) => {
                anyhow::bail!(TemplateInputError::UnknownVersion)
            }
            Some(version) => version,
            None => template.version,
        };
        let created = self
            .actions
            .create_action_from_template(
                principal,
                input,
                template_id,
                template.appearance,
                requester,
            )
            .await?;
        // The routine is made either way; without its version recorded it
        // counts as version 1, so at worst its owner is offered an update.
        if let Some(id) = created.id {
            let _ = self
                .templates
                .accept_version(&id, version)
                .await
                .inspect_err(|error| {
                    tracing::warn!(
                        ?error,
                        routine_id = %id,
                        version,
                        "could not record the template version a routine was activated from"
                    );
                });
        }
        Ok(created)
    }

    #[tracing::instrument(
        name = "routine.template.update.read",
        err,
        skip_all,
        fields(
            routine_id = %receipt.entity().entity_id,
            template_id = tracing::field::Empty,
            version = tracing::field::Empty,
        )
    )]
    async fn template_update(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<Option<RoutineTemplateUpdate>> {
        self.require_sharing(receipt.acting_user_id()).await?;
        let (id, template) = self.routine_template(&receipt).await?;
        let Some(template) = template else {
            return Ok(None);
        };
        let span = tracing::Span::current();
        span.record("template_id", tracing::field::display(template.id));
        span.record("version", template.version);
        let versions = self.templates.template_versions(&id).await?;
        if !versions.offers(template.version) {
            return Ok(None);
        }
        let previous = self
            .templates
            .get_template_version(&template.id, versions.accepted.unwrap_or(1))
            .await?;
        Ok(Some(RoutineTemplateUpdate {
            template,
            accepted_version: versions.accepted,
            ignored_version: versions.ignored,
            previous,
        }))
    }

    #[tracing::instrument(
        name = "routine.template.update.ignore",
        err,
        skip_all,
        fields(
            routine_id = %receipt.entity().entity_id,
            template_id = tracing::field::Empty,
            version = input.version,
        )
    )]
    async fn ignore_template_update(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        input: IgnoreTemplateUpdate,
    ) -> Result<()> {
        self.require_sharing(receipt.acting_user_id()).await?;
        let (id, _) = self.update_target(&receipt, input.version).await?;
        self.templates.ignore_version(&id, input.version).await
    }

    #[tracing::instrument(
        name = "routine.template.update.accept",
        err,
        skip_all,
        fields(
            routine_id = %receipt.entity().entity_id,
            template_id = tracing::field::Empty,
            version = input.version,
        )
    )]
    async fn accept_template_update(
        &self,
        receipt: EntityAccessReceipt<OwnerAccessLevel>,
        input: AcceptTemplateUpdate,
        requester: Requester,
    ) -> Result<ScheduledAction> {
        self.require_sharing(receipt.acting_user_id()).await?;
        let (id, _) = self.update_target(&receipt, input.version).await?;
        let edit = receipt.try_into_requirement::<EditAccessLevel>()?;
        // Saved as an ordinary edit first, so the update is accepted only once
        // the routine passes the same checks; accepting again repeats both.
        let updated = self
            .actions
            .update_action(edit, input.routine, requester)
            .await?;
        self.templates.accept_version(&id, input.version).await?;
        Ok(updated)
    }
}
