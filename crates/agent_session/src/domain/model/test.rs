use super::*;
use agent_runtime_protocol::domain::action::AgentActionId;

/// `turn_prompter_kind` reads back what was written; an unknown value
/// reads as a system turn's, never a person's or a program's.
#[test]
fn stored_prompter_kinds_read_back() {
    assert_eq!(PrompterKind::from_stored("user"), PrompterKind::User);
    assert_eq!(PrompterKind::from_stored("system"), PrompterKind::System);
    assert_eq!(PrompterKind::from_stored("program"), PrompterKind::Program);
    assert_eq!(PrompterKind::from_stored("bogus"), PrompterKind::System);
    assert_eq!(PrompterKind::Program.as_ref(), "program");
}

/// The fallback acts for nobody: a turn whose kind this build can't read
/// spends none of the owner's access, even with the owner on the row.
#[test]
fn an_unknown_kinds_turn_acts_for_nobody() {
    let prompter = TurnPrompter {
        kind: PrompterKind::from_stored("bogus"),
        action_id: AgentActionId::mint(),
        user: Some(MacroUserIdStr::try_from_email("owner@example.com").unwrap()),
        client: None,
    };
    assert_eq!(prompter.acting_user(), None);
}

/// A prompt rewritten by a less trusted kind takes that kind; a person's
/// edit never lifts one a program or nobody wrote.
#[test]
fn an_edit_keeps_the_less_trusted_kind() {
    use PrompterKind::{Program, System, User};
    for (kind, edit, kept) in [
        (User, User, User),
        (User, Program, Program),
        (User, System, System),
        (Program, User, Program),
        (Program, System, System),
        (System, User, System),
        (System, Program, System),
    ] {
        assert_eq!(kind.after_edit(edit), kept, "{kind:?} edited by {edit:?}");
    }
}

/// Serialized kinds decode through the same reader as the column.
#[test]
fn serialized_prompter_kinds_read_back() {
    for (wire, kind) in [
        ("user", PrompterKind::User),
        ("system", PrompterKind::System),
        ("program", PrompterKind::Program),
        ("bogus", PrompterKind::System),
    ] {
        assert_eq!(
            serde_json::from_value::<PrompterKind>(serde_json::json!(wire)).unwrap(),
            kind,
            "{wire}"
        );
    }
    assert_eq!(
        serde_json::to_value(PrompterKind::Program).unwrap(),
        serde_json::json!("program")
    );
}

/// An assignment's session, and a mention's when the agent is the owner's own,
/// is the owner's to follow from creation: a mention of anyone else's agent
/// and every other origin wait for a direct prompt, and a session that is not
/// a standalone one never follows on creation.
#[test]
fn an_assignment_or_own_agent_mention_session_follows_its_owner_from_creation() {
    use crate::domain::sharing::SessionBotOwnership;
    use trigger_context::TriggerOrigin;
    use trigger_context::origin::Caller;

    let owner = MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap();
    let by = Caller::Person {
        user: owner.clone(),
    };
    let assigned = TriggerOrigin::TaskAssigned {
        by: by.clone(),
        task: "task".to_owned(),
    };
    let inherited = TriggerOrigin::ProjectInherited {
        by: by.clone(),
        task: "task".to_owned(),
        project: Uuid::nil(),
    };
    let mentioned = TriggerOrigin::Mentioned {
        by,
        message_id: Uuid::nil(),
    };
    let every_bot = [
        SessionBotOwnership::SessionOwner,
        SessionBotOwnership::OtherUser,
        SessionBotOwnership::Shared,
    ];

    // An assignment follows whoever's agent runs it.
    for bot in every_bot {
        assert!(
            SessionPurpose::Standalone.owner_follows(&assigned, bot),
            "{bot:?}"
        );
        assert!(
            SessionPurpose::Standalone.owner_follows(&inherited, bot),
            "{bot:?}"
        );
    }

    // A mention follows only when the agent is the owner's own: every @Macro
    // or team-agent mention would otherwise fill its owner's Agents list.
    assert!(
        SessionPurpose::Standalone.owner_follows(&mentioned, SessionBotOwnership::SessionOwner)
    );
    for bot in [SessionBotOwnership::OtherUser, SessionBotOwnership::Shared] {
        assert!(
            !SessionPurpose::Standalone.owner_follows(&mentioned, bot),
            "{bot:?}"
        );
    }

    for origin in [
        TriggerOrigin::Requested { by: owner },
        TriggerOrigin::Unknown,
    ] {
        for bot in every_bot {
            assert!(
                !SessionPurpose::Standalone.owner_follows(&origin, bot),
                "{origin:?} {bot:?}"
            );
        }
    }
    for purpose in [
        SessionPurpose::Warm,
        SessionPurpose::AgentDm,
        SessionPurpose::Dispatched,
        SessionPurpose::Background,
    ] {
        for origin in [&assigned, &mentioned] {
            assert!(
                !purpose.owner_follows(origin, SessionBotOwnership::SessionOwner),
                "{purpose:?} {origin:?}"
            );
        }
    }
}
