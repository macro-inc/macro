use super::*;

fn configuration(assignee: StarterAssignee) -> ProjectTemplateConfiguration {
    ProjectTemplateConfiguration {
        title: None,
        share_with_team: None,
        dates: None,
        property_ids: Vec::new(),
        defaults: Vec::new(),
        description_markdown: String::new(),
        starter_tasks: vec![StarterTask {
            task_template_id: None,
            configuration: TaskTemplateConfiguration {
                title: Some("Draft the brief".into()),
                share_with_team: None,
                dates: None,
                property_ids: Vec::new(),
                defaults: Vec::new(),
                description_markdown: String::new(),
            },
            assignee,
            agent: None,
        }],
    }
}

fn person(user_id: &str) -> StarterAssignee {
    StarterAssignee::Person {
        user_id: user_id.into(),
    }
}

/// A starter task's agent goes in its `agent`, never its assignee; saying so
/// names that field.
#[test]
fn a_starter_assigned_to_an_agent_is_refused_naming_its_agent_field() {
    let refused = configuration(person("bot|01928f3e-6a2b-7c3d-8e4f-00000000a001")).validate();
    assert!(
        matches!(refused, Err(Error::AgentAsAssignee)),
        "{refused:?}"
    );
    assert!(Error::AgentAsAssignee.to_string().contains("`agent`"));

    for assignee in [
        person("macro|ana@example.com"),
        // A hosted agent teammate is a person-like user.
        person("macro|teammate@example.invalid"),
        StarterAssignee::Lead,
        StarterAssignee::Unassigned,
    ] {
        configuration(assignee).validate().unwrap();
    }
}
