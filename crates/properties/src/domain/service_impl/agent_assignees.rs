//! Agents in a task's or project's Assignees: at most one, and only agents
//! the writer may use. Adding an agent starts it working (`agent_trigger`), so
//! both rules are checked where every Assignees write passes.

use bot_id::{BotId, BotIdStr};
use entity_access::domain::models::EntityAccessAuth;
use macro_event_broker::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use models_properties::EntityType;
use models_properties::service::property_value::PropertyValue;
use system_properties::SystemPropertyKey;

use crate::domain::error::PropertiesErr;
use crate::domain::model::{EditReceipt, PropertyAccessReceiptExt};
use crate::domain::ports::{
    AgentAssignees, NotificationService, PermissionService, PropertiesRepo,
};
use crate::domain::service_impl::PropertiesServiceImpl;

/// The agents in an Assignees value, in order, each once. People, including
/// hosted teammates (`macro|`), are not agents.
pub(crate) fn assigned_agents(value: Option<&PropertyValue>) -> Vec<BotId> {
    let Some(PropertyValue::EntityRef(references)) = value else {
        return Vec::new();
    };
    let mut agents = Vec::new();
    for reference in references {
        if reference.entity_type != EntityType::User {
            continue;
        }
        if let Ok(agent) = BotIdStr::parse_from_str(&reference.entity_id)
            && !agents.contains(&agent.bot_id())
        {
            agents.push(agent.bot_id());
        }
    }
    agents
}

/// What the entity is called in a refusal.
fn entity_noun(entity_type: EntityType) -> &'static str {
    match entity_type {
        EntityType::Initiative => "project",
        _ => "task",
    }
}

impl<R, P, N, B> PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
    anyhow::Error: From<R::Err> + From<P::Err> + From<N::Err>,
{
    /// Refuse an Assignees write that adds an agent when the result would
    /// hold more than one, or that adds an agent the writer can't use. Only
    /// newly added agents are checked, so a write that adds none always
    /// passes: an entity that already holds several agents stays editable.
    /// Internal (machine) writes skip the access rule, not the one-agent rule.
    #[tracing::instrument(
        skip_all,
        fields(entity_id = %access.entity_id(), ?entity_type, agents = tracing::field::Empty),
        err
    )]
    pub(crate) async fn check_agent_assignees(
        &self,
        access: &EditReceipt,
        entity_type: EntityType,
        value: Option<&PropertyValue>,
    ) -> Result<(), PropertiesErr> {
        let next = assigned_agents(value);
        tracing::Span::current().record("agents", next.len());
        if next.is_empty() {
            return Ok(());
        }
        let previous = self
            .repository
            .get_entity_property_value(
                access.entity_id(),
                entity_type,
                SystemPropertyKey::ASSIGNEES_UUID,
            )
            .await
            .map_err(anyhow::Error::from)?;
        let previous = assigned_agents(previous.as_ref());
        let writer = match access.auth() {
            EntityAccessAuth::Internal => AssigningWriter::Internal,
            _ => AssigningWriter::Person(access.acting_user_id()),
        };
        self.check_added_agents(writer, entity_type, &next, &previous)
            .await
    }

    /// [`Self::check_agent_assignees`] for an entity about to be created:
    /// nothing is assigned yet, so every agent in `value` is added.
    pub(crate) async fn check_new_agent_assignees(
        &self,
        acting_user: Option<&MacroUserIdStr<'static>>,
        entity_type: EntityType,
        value: Option<&PropertyValue>,
    ) -> Result<(), PropertiesErr> {
        let next = assigned_agents(value);
        if next.is_empty() {
            return Ok(());
        }
        self.check_added_agents(
            AssigningWriter::Person(acting_user),
            entity_type,
            &next,
            &[],
        )
        .await
    }

    async fn check_added_agents(
        &self,
        writer: AssigningWriter<'_>,
        entity_type: EntityType,
        next: &[BotId],
        previous: &[BotId],
    ) -> Result<(), PropertiesErr> {
        let added = next
            .iter()
            .filter(|agent| !previous.contains(agent))
            .copied()
            .collect::<Vec<_>>();
        if added.is_empty() {
            return Ok(());
        }
        let agents = self
            .agent_assignees
            .as_deref()
            .ok_or(PropertiesErr::PermissionServiceNotConfigured)?;

        if next.len() > 1 {
            let noun = entity_noun(entity_type);
            // The agent already there is named only to a writer who may use
            // it; anyone else's private agent stays unnamed.
            let kept = next.iter().find(|agent| previous.contains(agent));
            let visible_name = match (kept, writer) {
                (Some(kept), AssigningWriter::Person(Some(user))) => agents
                    .agent(Some(user), *kept)
                    .await?
                    .filter(|agent| agent.assignable)
                    .map(|agent| agent.name),
                _ => None,
            };
            let message = match (kept, visible_name) {
                (Some(_), Some(name)) => {
                    format!("A {noun} can have one agent: {name} is already assigned")
                }
                (Some(_), None) => {
                    format!("A {noun} can have one agent: remove the current agent first")
                }
                (None, _) => format!("A {noun} can have only one agent"),
            };
            return Err(PropertiesErr::Validation(message));
        }

        let AssigningWriter::Person(user) = writer else {
            return Ok(());
        };
        for agent in added {
            refuse_unassignable(agents, user, agent).await?;
        }
        Ok(())
    }
}

/// Who adds an agent: a trusted internal write, or a person (none for a
/// bot acting for a team or a channel, which may then assign no agent).
#[derive(Clone, Copy)]
enum AssigningWriter<'a> {
    Internal,
    Person(Option<&'a MacroUserIdStr<'static>>),
}

/// An agent the writer may not use is refused without its name, which
/// would leak someone else's private agent.
async fn refuse_unassignable(
    agents: &dyn AgentAssignees,
    user: Option<&MacroUserIdStr<'static>>,
    agent: BotId,
) -> Result<(), PropertiesErr> {
    match agents.agent(user, agent).await? {
        Some(found) if found.assignable => Ok(()),
        Some(_) | None => Err(PropertiesErr::Validation(
            "You can't assign this agent".to_string(),
        )),
    }
}
