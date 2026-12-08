use super::*;

fn default(agent_id: &str, model: Option<&str>) -> AgentDefault {
    AgentDefault {
        agent_id: agent_id.to_owned(),
        model: model.map(str::to_owned),
    }
}

#[test]
fn accepts_unset_modes_and_agents_without_a_model() {
    let defaults = AgentDefaults {
        chat: Some(default("macro", None)),
        code: None,
    };
    assert!(defaults.validate().is_ok());
    assert!(AgentDefaults::default().validate().is_ok());
}

#[test]
fn rejects_blank_or_oversized_ids() {
    let blank_agent = AgentDefaults {
        chat: Some(default("  ", None)),
        code: None,
    };
    let blank_model = AgentDefaults {
        chat: None,
        code: Some(default("macro", Some(""))),
    };
    let long_model = AgentDefaults {
        chat: None,
        code: Some(default("macro", Some(&"m".repeat(257)))),
    };
    for defaults in [blank_agent, blank_model, long_model] {
        assert!(matches!(
            defaults.validate(),
            Err(AgentSessionError::InvalidAgentDefaults(_))
        ));
    }
}
