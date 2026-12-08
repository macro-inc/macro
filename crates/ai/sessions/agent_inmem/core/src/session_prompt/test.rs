use agent_session_core::model::AgentSessionId;

use super::{FrozenPrompt, PromptFacts, SessionPrompts};

fn facts(memory: Option<&str>, integrations: &[&str]) -> PromptFacts {
    PromptFacts {
        memory: memory.map(str::to_owned),
        integrations: integrations.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn requests(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("request {index}")).collect()
}

#[test]
fn the_first_turn_freezes_what_it_sees() {
    let prompts = SessionPrompts::default();
    let frozen = prompts.freeze(
        AgentSessionId::new(),
        0,
        &requests(1),
        facts(Some("likes tea"), &["Linear"]),
    );

    assert_eq!(
        frozen,
        FrozenPrompt {
            facts: facts(Some("likes tea"), &["Linear"]),
            updates: Vec::new(),
        }
    );
}

#[test]
fn a_later_change_rides_on_the_request_that_saw_it_and_stays_there() {
    let prompts = SessionPrompts::default();
    let session = AgentSessionId::new();
    prompts.freeze(
        session,
        0,
        &requests(1),
        facts(Some("likes tea"), &["Linear"]),
    );

    let second = prompts.freeze(
        session,
        0,
        &requests(2),
        facts(Some("likes coffee"), &["Linear", "PostHog"]),
    );
    let third = prompts.freeze(
        session,
        0,
        &requests(3),
        facts(Some("likes coffee"), &["Linear", "PostHog"]),
    );

    assert_eq!(second.facts, facts(Some("likes tea"), &["Linear"]));
    assert_eq!(third.facts, second.facts);
    assert_eq!(second.updates.len(), 1);
    assert_eq!(third.updates, second.updates);
    let (at, update) = &second.updates[0];
    assert_eq!(*at, 1);
    assert!(update.contains("<user_memory>\nlikes coffee\n</user_memory>"));
    assert!(update.contains("- PostHog"));
}

#[test]
fn only_what_the_model_was_not_told_becomes_an_update() {
    let prompts = SessionPrompts::default();
    let session = AgentSessionId::new();
    prompts.freeze(session, 0, &requests(1), facts(Some("a"), &[]));
    prompts.freeze(session, 0, &requests(2), facts(Some("b"), &[]));

    let back = prompts.freeze(session, 0, &requests(3), facts(Some("a"), &[]));

    assert_eq!(back.updates.len(), 2);
    assert!(
        back.updates[1]
            .1
            .contains("<user_memory>\na\n</user_memory>")
    );
    assert!(!back.updates[1].1.contains("integrations"));
}

#[test]
fn a_request_that_runs_again_replaces_its_update() {
    let prompts = SessionPrompts::default();
    let session = AgentSessionId::new();
    prompts.freeze(session, 0, &requests(1), facts(None, &[]));
    prompts.freeze(session, 0, &requests(2), facts(Some("b"), &[]));

    let again = prompts.freeze(session, 0, &requests(2), facts(Some("c"), &[]));

    assert_eq!(again.updates.len(), 1);
    assert!(
        again.updates[0]
            .1
            .contains("<user_memory>\nc\n</user_memory>")
    );
}

#[test]
fn a_summary_that_replaces_the_first_request_freezes_afresh() {
    let prompts = SessionPrompts::default();
    let session = AgentSessionId::new();
    prompts.freeze(session, 0, &requests(1), facts(Some("a"), &[]));
    prompts.freeze(session, 0, &requests(2), facts(Some("b"), &[]));

    let summarized = prompts.freeze(
        session,
        1,
        &["summary preamble".to_owned(), "request 2".to_owned()],
        facts(Some("b"), &[]),
    );

    assert_eq!(
        summarized,
        FrozenPrompt {
            facts: facts(Some("b"), &[]),
            updates: Vec::new(),
        }
    );
}

#[test]
fn a_new_generation_freezes_afresh_even_with_the_same_opening_text() {
    let prompts = SessionPrompts::default();
    let session = AgentSessionId::new();
    let opening = vec!["same opener".to_owned()];
    prompts.freeze(session, 0, &opening, facts(Some("old memory"), &["Linear"]));

    let restarted = prompts.freeze(
        session,
        1,
        &opening,
        facts(Some("new memory"), &["Linear", "Notion"]),
    );

    assert_eq!(
        restarted,
        FrozenPrompt {
            facts: facts(Some("new memory"), &["Linear", "Notion"]),
            updates: Vec::new(),
        }
    );
}

#[test]
fn releasing_a_session_clears_its_frozen_prompt() {
    let prompts = SessionPrompts::default();
    let session = AgentSessionId::new();
    let opening = vec!["same opener".to_owned()];
    prompts.freeze(session, 0, &opening, facts(Some("old memory"), &["Linear"]));

    prompts.release(session);

    let reattached = prompts.freeze(session, 0, &opening, facts(Some("new memory"), &[]));
    assert_eq!(
        reattached,
        FrozenPrompt {
            facts: facts(Some("new memory"), &[]),
            updates: Vec::new(),
        }
    );
}
