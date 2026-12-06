//! The Agent field: the one in-app agent (`bot|` user) that works on a task
//! or project automatically. Agents never sit in Assignees.

use bot_id::{BotId, BotIdStr};
use entity_access::domain::models::EntityAccessAuth;
use macro_event_broker::MacroEventBroker;
use models_properties::service::property_value::PropertyValue;
use models_properties::{EntityReference, EntityType};

use crate::domain::error::PropertiesErr;
use crate::domain::model::EditReceipt;
use crate::domain::ports::{
    AgentEligibilityVerdict, NotificationService, PermissionService, PropertiesRepo,
};
use crate::domain::service_impl::PropertiesServiceImpl;

/// Refuse an Assignees value naming an in-app agent: agents work from the
/// Agent field, which says they start on their own.
pub(crate) fn reject_agents_in_assignees(
    value: Option<&PropertyValue>,
) -> Result<(), PropertiesErr> {
    let Some(PropertyValue::EntityRef(references)) = value else {
        return Ok(());
    };
    if references
        .iter()
        .any(|reference| BotIdStr::parse_from_str(&reference.entity_id).is_ok())
    {
        return Err(PropertiesErr::Validation(
            "Agents can't be assignees: set the agent in the `agent` field (the Agent property) \
             instead"
                .to_string(),
        ));
    }
    Ok(())
}

/// The agent an Agent value names, or `None` when it is empty. Refuses more
/// than one reference and anything that isn't an in-app agent.
pub(crate) fn agent_of(value: Option<&PropertyValue>) -> Result<Option<BotId>, PropertiesErr> {
    let references = match value {
        None => return Ok(None),
        Some(PropertyValue::EntityRef(references)) => references,
        Some(_) => {
            return Err(PropertiesErr::Validation(
                "Agent must reference an agent".to_string(),
            ));
        }
    };
    let reference = match references.as_slice() {
        [] => return Ok(None),
        [reference] => reference,
        _ => {
            return Err(PropertiesErr::Validation(
                "Agent holds one agent; pick a single agent".to_string(),
            ));
        }
    };
    if reference.entity_type != EntityType::User {
        return Err(PropertiesErr::Validation(
            "Agent must reference an agent".to_string(),
        ));
    }
    BotIdStr::parse_from_str(&reference.entity_id)
        .map(|bot| Some(bot.bot_id()))
        .map_err(|_| {
            PropertiesErr::Validation(
                "Agent takes an in-app agent; people and agent teammates go in Assignees"
                    .to_string(),
            )
        })
}

/// The stored form of an Agent value naming `agent`.
pub(crate) fn agent_value(agent: BotId) -> PropertyValue {
    PropertyValue::EntityRef(vec![EntityReference {
        entity_id: BotIdStr::from(agent).to_string(),
        entity_type: EntityType::User,
        specific_message_id: None,
    }])
}

impl<R, P, N, B> PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
{
    /// Accept only a single agent the setter may put to work: a runnable
    /// in-app agent, not deleted, that is theirs, their team's, or a system
    /// agent. Returns the value in canonical form; an empty value clears.
    pub(crate) async fn validate_agent(
        &self,
        access: &EditReceipt,
        value: Option<PropertyValue>,
    ) -> Result<Option<PropertyValue>, PropertiesErr> {
        let Some(agent) = agent_of(value.as_ref())? else {
            return Ok(value);
        };
        let setter = match access.auth() {
            EntityAccessAuth::Internal => None,
            EntityAccessAuth::Authenticated(_) | EntityAccessAuth::Bot(_) => {
                Some(access.acting_user_id().ok_or_else(|| {
                    PropertiesErr::Validation(
                        "Only a person, or an agent acting for one, can set the Agent".to_string(),
                    )
                })?)
            }
            EntityAccessAuth::Unauthenticated => return Err(PropertiesErr::PermissionDenied),
        };
        let eligibility = self.agent_eligibility.as_ref().ok_or_else(|| {
            PropertiesErr::Repo(anyhow::anyhow!("agent eligibility is not configured"))
        })?;
        let verdict = eligibility
            .eligibility(setter, agent)
            .await
            .map_err(PropertiesErr::Repo)?;
        tracing::debug!(?verdict, "checked agent eligibility");
        match verdict {
            AgentEligibilityVerdict::Eligible => Ok(Some(agent_value(agent))),
            AgentEligibilityVerdict::NotAnAgent => Err(PropertiesErr::Validation(
                "That bot isn't an agent that can work on tasks".to_string(),
            )),
            AgentEligibilityVerdict::Unavailable => Err(PropertiesErr::Validation(
                "That agent doesn't exist or was deleted".to_string(),
            )),
            AgentEligibilityVerdict::NotYours => Err(PropertiesErr::Validation(
                "You can't use that agent: it's private to someone else or to a team you're not in"
                    .to_string(),
            )),
        }
    }
}
