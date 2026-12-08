use super::*;

#[test]
fn a_kind_this_build_does_not_know_decodes_as_unknown() {
    let origin: TriggerOrigin =
        serde_json::from_value(serde_json::json!({"origin": "from_the_future", "field": 1}))
            .unwrap();

    assert_eq!(origin, TriggerOrigin::Unknown);
}

#[test]
fn an_agent_task_assignment_reads_back_with_its_lineage() {
    let encoded = serde_json::json!({
        "origin": "task_assigned",
        "task": "task-1",
        "by": {
            "type": "agent",
            "bot": "01a0fd65-0ef7-763f-86ba-f065d75eaa66",
            "on_behalf_of": "macro|user@example.com",
            "lineage": {
                "type": "session",
                "session": "01a1a9da-8e60-7e60-9678-68ce6e69e117",
                "root": {"type": "routine", "routine": "01a1a90c-c2cb-7f25-8b21-0de250451c91"},
            },
        },
    });

    let origin: TriggerOrigin = serde_json::from_value(encoded).unwrap();

    let TriggerOrigin::TaskAssigned {
        by: Caller::Agent(actor),
        ..
    } = origin
    else {
        panic!("expected an agent's assignment");
    };
    let Lineage::Session { root, .. } = actor.lineage else {
        panic!("expected a known session");
    };
    assert_eq!(
        root,
        Root::Routine {
            routine: "01a1a90c-c2cb-7f25-8b21-0de250451c91".parse().unwrap()
        }
    );
}

fn person(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).unwrap()
}

#[test]
fn a_chain_s_root_is_the_first_cause_that_is_not_an_agent() {
    let routine = Uuid::now_v7();
    let agent = |lineage| {
        Caller::Agent(AgentActor {
            bot: BotId::new_from_uuid(Uuid::now_v7()),
            on_behalf_of: person("for@example.com"),
            lineage,
        })
    };
    let assigned = |by| TriggerOrigin::TaskAssigned {
        by,
        task: "task-1".to_owned(),
    };

    assert_eq!(
        assigned(Caller::Person {
            user: person("by@example.com")
        })
        .chain_root(),
        Some(Root::Person {
            user: person("by@example.com")
        })
    );
    assert_eq!(
        assigned(agent(Lineage::Session {
            session: Uuid::now_v7(),
            root: Root::Routine { routine },
        }))
        .chain_root(),
        Some(Root::Routine { routine })
    );
    assert_eq!(
        assigned(agent(Lineage::Unattributed)).chain_root(),
        Some(Root::Person {
            user: person("for@example.com")
        })
    );
    assert_eq!(TriggerOrigin::Unknown.chain_root(), None);
}

#[test]
fn only_an_action_causes_a_session_others_ask_for_theirs() {
    assert!(
        TriggerOrigin::Dispatched {
            on_behalf_of: person("for@example.com")
        }
        .caused_by_action()
    );
    assert!(
        !TriggerOrigin::Requested {
            by: person("by@example.com")
        }
        .caused_by_action()
    );
    assert!(!TriggerOrigin::Unknown.caused_by_action());
}
