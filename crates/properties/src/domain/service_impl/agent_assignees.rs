//! Agents in a task's or project's Assignees: at most one, and only agents
//! the writer may use. Adding an agent starts it working (`agent_trigger`), so
//! both rules are checked where every Assignees write passes.

use bot_id::{BotId, BotIdStr};
use entity_access::domain::models::EntityAccessAuth;
use macro_event_broker::MacroEventBroker;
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
            let message = match next.iter().find(|agent| previous.contains(agent)) {
                Some(kept) => {
                    let name = agents
                        .agent(None, *kept)
                        .await?
                        .map_or_else(|| "another agent".to_string(), |agent| agent.name);
                    format!("A {noun} can have one agent: {name} is already assigned")
                }
                None => format!("A {noun} can have only one agent"),
            };
            return Err(PropertiesErr::Validation(message));
        }

        if matches!(access.auth(), EntityAccessAuth::Internal) {
            return Ok(());
        }
        let user = access.acting_user_id();
        for agent in added {
            refuse_unassignable(agents, user, agent).await?;
        }
        Ok(())
    }
}

/// An agent nobody acting here may use is refused by name when it has one.
async fn refuse_unassignable(
    agents: &dyn AgentAssignees,
    user: Option<&macro_user_id::user_id::MacroUserIdStr<'static>>,
    agent: BotId,
) -> Result<(), PropertiesErr> {
    match agents.agent(user, agent).await? {
        Some(found) if found.assignable => Ok(()),
        Some(found) => Err(PropertiesErr::Validation(format!(
            "You can't assign {}",
            found.name
        ))),
        None => Err(PropertiesErr::Validation(
            "You can't assign this agent".to_string(),
        )),
    }
}
