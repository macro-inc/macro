use super::*;
use crate::domain::permissions::fake::{FakeCatalog, FakePolicies};
use crate::domain::permissions::{MethodKey, SetBy};
use uuid::Uuid;

struct Fixture {
    policies: Arc<FakePolicies>,
    settings: PermissionSettings,
    subject: PermissionSubject,
}

fn fixture() -> Fixture {
    let catalog: Arc<dyn MethodCatalog> = Arc::new(FakeCatalog::sample());
    let policies = Arc::new(FakePolicies::new(catalog.clone()));
    let settings = PermissionSettings::new(policies.clone(), catalog);
    let subject = PermissionSubject {
        user: MacroUserIdStr::parse_from_str("macro|owner@example.com").expect("user id"),
        agent: BotId::new_from_uuid(Uuid::from_u128(0xa6e7)),
        session: AgentSessionId::new_from_uuid(Uuid::from_u128(0x5e55)),
    };
    Fixture {
        policies,
        settings,
        subject,
    }
}

impl Fixture {
    fn set(&self, target: Target, state: PermissionState) -> PolicyId {
        self.policies
            .set(&self.subject.user, self.subject.agent, target, state)
    }

    async fn effective(&self, target: Target) -> (PermissionState, Level) {
        let effective = self
            .policies
            .effective(
                &self.subject.user,
                self.subject.agent,
                self.subject.session,
                &[target],
            )
            .await
            .expect("effective");
        (effective[0].state, effective[0].level)
    }

    async fn change(
        &self,
        set: Vec<(Target, PermissionState)>,
    ) -> Result<PermissionsChanged, PermissionSettingsError> {
        self.settings
            .change(
                &self.subject,
                set.into_iter()
                    .map(|(target, state)| PermissionChange { target, state })
                    .collect(),
                "The person asked.".into(),
            )
            .await
    }
}

fn kind(kind: Kind) -> Target {
    Target::Kind { kind }
}

fn entity(entity: &str, kind: Kind) -> Target {
    Target::EntityKind {
        entity: entity.into(),
        kind,
    }
}

fn method(key: &str) -> Target {
    Target::Method { method: key.into() }
}

fn invalid(error: PermissionSettingsError) -> String {
    match error {
        PermissionSettingsError::Invalid(text) => text,
        other => panic!("expected an invalid-request error, got {other:?}"),
    }
}

#[tokio::test]
async fn show_without_targets_lists_kinds_then_policy_entries() {
    let f = fixture();
    let policy = f.set(kind(Kind::Send), PermissionState::Ask);
    f.set(entity("tasks", Kind::Write), PermissionState::Deny);
    f.set(method("email.send"), PermissionState::Allow);

    let shown = f
        .settings
        .show(
            &f.subject,
            vec![],
            Some("  You asked what I can do.  ".into()),
        )
        .await
        .expect("show");

    assert_eq!(shown.policy_id, policy);
    assert_eq!(shown.agent_id, f.subject.agent);
    assert_eq!(shown.session_id, f.subject.session);
    assert_eq!(shown.reason.as_deref(), Some("You asked what I can do."));
    let rows: Vec<_> = shown
        .rows
        .iter()
        .map(|row| (row.target.clone(), row.state, row.level))
        .collect();
    // The send kind is both a kind row and a policy entry: shown once.
    assert_eq!(
        rows,
        [
            (kind(Kind::Read), PermissionState::Allow, Level::Default),
            (kind(Kind::Write), PermissionState::Allow, Level::Default),
            (kind(Kind::Send), PermissionState::Ask, Level::Kind),
            (kind(Kind::Delete), PermissionState::Allow, Level::Default),
            (
                entity("tasks", Kind::Write),
                PermissionState::Deny,
                Level::EntityKind
            ),
            (method("email.send"), PermissionState::Allow, Level::Method),
        ]
    );
    // Kinds list no methods; entity × kind and method rows list theirs.
    assert!(shown.rows[0].methods.is_none());
    let task_writes: Vec<_> = shown.rows[4]
        .methods
        .as_ref()
        .expect("methods")
        .iter()
        .map(|info| info.method.as_str().to_owned())
        .collect();
    assert_eq!(task_writes, ["tasks.create", "Task.rename"]);
    assert_eq!(shown.rows[5].methods.as_ref().map(Vec::len), Some(1));
    assert!(
        shown.message.contains("6 permission rows"),
        "{}",
        shown.message
    );
}

#[tokio::test]
async fn show_named_targets_reads_effective_state_including_the_session() {
    let f = fixture();
    f.set(kind(Kind::Send), PermissionState::Ask);
    f.policies
        .allow_for_session(f.subject.session, &[MethodKey::from("email.send")])
        .await
        .expect("allow");

    let shown = f
        .settings
        .show(
            &f.subject,
            vec![
                method("email.send"),
                method("Draft.send"),
                entity("email", Kind::Send),
            ],
            None,
        )
        .await
        .expect("show");
    let rows: Vec<_> = shown
        .rows
        .iter()
        .map(|row| (row.state, row.level))
        .collect();
    assert_eq!(
        rows,
        [
            (PermissionState::Allow, Level::Session),
            (PermissionState::Ask, Level::Kind),
            (PermissionState::Ask, Level::Kind),
        ]
    );
    assert!(shown.reason.is_none());
}

#[tokio::test]
async fn unknown_targets_are_errors_the_agent_can_fix() {
    let f = fixture();
    let unknown_method = invalid(
        f.settings
            .show(&f.subject, vec![method("Task.renam")], None)
            .await
            .expect_err("unknown method"),
    );
    assert_eq!(
        unknown_method,
        "The SDK has no method `Task.renam`. Use a method key as it is called, e.g. `tasks.create` or `Task.rename`; nothing was changed."
    );
    let unknown_entity = invalid(
        f.change(vec![(entity("taks", Kind::Write), PermissionState::Deny)])
            .await
            .expect_err("unknown entity"),
    );
    assert_eq!(
        unknown_entity,
        "The SDK has no entity `taks`. Use an SDK entity name as DescribeCodeTools lists it (e.g. `tasks`, `email`); nothing was changed."
    );
    let empty_selection = invalid(
        f.change(vec![(entity("tasks", Kind::Send), PermissionState::Deny)])
            .await
            .expect_err("no such methods"),
    );
    assert_eq!(
        empty_selection,
        "`tasks` has no send methods; target a kind it has, a whole kind, or one method. Nothing was changed."
    );
    // A bad target in a mixed set changes nothing, not even the valid ones.
    let mixed = f
        .change(vec![
            (kind(Kind::Delete), PermissionState::Deny),
            (method("nope.x"), PermissionState::Deny),
        ])
        .await;
    assert!(mixed.is_err());
    assert_eq!(
        f.effective(kind(Kind::Delete)).await,
        (PermissionState::Allow, Level::Default)
    );
}

#[tokio::test]
async fn malformed_requests_are_refused_with_how_to_fix_them() {
    let f = fixture();
    let empty = invalid(f.change(vec![]).await.expect_err("empty set"));
    assert_eq!(empty, "set must name 1 to 50 targets; nothing was changed.");

    let twice = invalid(
        f.change(vec![
            (kind(Kind::Send), PermissionState::Ask),
            (kind(Kind::Send), PermissionState::Deny),
        ])
        .await
        .expect_err("duplicate"),
    );
    assert_eq!(
        twice,
        "kind send is in set twice; name each target once. Nothing was changed."
    );

    let blank = invalid(
        f.settings
            .change(
                &f.subject,
                vec![PermissionChange {
                    target: kind(Kind::Send),
                    state: PermissionState::Ask,
                }],
                "   ".into(),
            )
            .await
            .expect_err("blank reason"),
    );
    assert_eq!(
        blank,
        "reason is empty; say in one plain sentence why, for the person. Nothing was changed."
    );

    let too_many = invalid(
        f.settings
            .show(&f.subject, vec![kind(Kind::Read); MAX_TARGETS + 1], None)
            .await
            .expect_err("too many"),
    );
    assert_eq!(
        too_many,
        "Name at most 50 targets, or none to show them all."
    );

    let long = invalid(
        f.settings
            .show(&f.subject, vec![], Some("x".repeat(MAX_REASON_CHARS + 1)))
            .await
            .expect_err("long reason"),
    );
    assert!(
        long.starts_with("reason is longer than 500 characters"),
        "{long}"
    );
}

#[tokio::test]
async fn stricter_settings_apply_at_once_as_the_agent() {
    let f = fixture();
    let changed = f
        .change(vec![
            (kind(Kind::Delete), PermissionState::Deny),
            (method("email.send"), PermissionState::Ask),
        ])
        .await
        .expect("change");

    assert_eq!(
        changed.applied,
        [
            AppliedChange {
                target: kind(Kind::Delete),
                from: PermissionState::Allow,
                to: PermissionState::Deny,
            },
            AppliedChange {
                target: method("email.send"),
                from: PermissionState::Allow,
                to: PermissionState::Ask,
            },
        ]
    );
    assert!(changed.proposed.is_empty());
    assert_eq!(changed.reason, "The person asked.");
    assert_eq!(
        f.effective(method("Task.delete")).await,
        (PermissionState::Deny, Level::Kind)
    );
    let view = f
        .policies
        .view(&f.subject.user, f.subject.agent)
        .await
        .expect("view");
    assert_eq!(changed.policy_id, view.policy_id);
    assert!(
        view.entries
            .iter()
            .all(|entry| entry.set_by == SetBy::Agent)
    );
    assert_eq!(
        changed.message,
        "Applied now: kind delete is now deny; method email.send is now ask. Tightening with ChangePermissions applies at once; anything looser is only a proposal until the person applies it in the chat card. Never try blocked or declined work another way."
    );
}

#[tokio::test]
async fn looser_settings_are_proposed_and_change_nothing() {
    let f = fixture();
    let policy = f.set(kind(Kind::Send), PermissionState::Deny);
    f.set(entity("tasks", Kind::Write), PermissionState::Ask);

    let changed = f
        .change(vec![
            (kind(Kind::Send), PermissionState::Allow),
            (entity("tasks", Kind::Write), PermissionState::Allow),
        ])
        .await
        .expect("change");

    assert!(changed.applied.is_empty());
    assert_eq!(changed.policy_id, policy);
    assert_eq!(
        changed.proposed,
        [
            ProposedChange {
                target: kind(Kind::Send),
                current: PermissionState::Deny,
                proposed: PermissionState::Allow,
                method_count: 2,
            },
            ProposedChange {
                target: entity("tasks", Kind::Write),
                current: PermissionState::Ask,
                proposed: PermissionState::Allow,
                method_count: 2,
            },
        ]
    );
    assert_eq!(
        f.effective(kind(Kind::Send)).await,
        (PermissionState::Deny, Level::Kind)
    );
    assert!(
        changed
            .message
            .contains("Not in effect: the person must apply it in the chat card"),
        "{}",
        changed.message
    );
}

#[tokio::test]
async fn a_mixed_set_applies_the_stricter_and_proposes_the_looser() {
    let f = fixture();
    f.set(kind(Kind::Send), PermissionState::Ask);

    let changed = f
        .change(vec![
            (method("email.send"), PermissionState::Allow),
            (kind(Kind::Delete), PermissionState::Ask),
            (method("Draft.send"), PermissionState::Ask),
        ])
        .await
        .expect("change");

    assert_eq!(
        changed.applied,
        [AppliedChange {
            target: kind(Kind::Delete),
            from: PermissionState::Allow,
            to: PermissionState::Ask,
        }]
    );
    assert_eq!(
        changed.proposed,
        [ProposedChange {
            target: method("email.send"),
            current: PermissionState::Ask,
            proposed: PermissionState::Allow,
            method_count: 1,
        }]
    );
    assert_eq!(
        changed.message,
        "Applied now: kind delete is now ask. Proposed to the person: method email.send from ask to allow. Not in effect: the person must apply it in the chat card, so stop here and let them decide; don't retry the work until they have. Unchanged: method Draft.send is already ask. Tightening with ChangePermissions applies at once; anything looser is only a proposal until the person applies it in the chat card. Never try blocked or declined work another way."
    );
    assert_eq!(
        f.effective(method("email.send")).await,
        (PermissionState::Ask, Level::Kind)
    );
    // Draft.send already resolved to ask: no entry was written for it.
    let view = f
        .policies
        .view(&f.subject.user, f.subject.agent)
        .await
        .expect("view");
    assert!(
        !view
            .entries
            .iter()
            .any(|entry| entry.target == method("Draft.send"))
    );
}

#[tokio::test]
async fn tightening_compares_with_the_effective_state_not_the_entry() {
    let f = fixture();
    // An entity × kind entry is stricter than its kind: a method under it
    // is already denied, so setting the method to ask is a loosening.
    f.set(kind(Kind::Write), PermissionState::Ask);
    f.set(entity("tasks", Kind::Write), PermissionState::Deny);

    let changed = f
        .change(vec![
            (method("Task.rename"), PermissionState::Ask),
            (method("Document.rename"), PermissionState::Deny),
        ])
        .await
        .expect("change");
    assert_eq!(changed.proposed.len(), 1);
    assert_eq!(changed.proposed[0].target, method("Task.rename"));
    assert_eq!(changed.proposed[0].current, PermissionState::Deny);
    assert_eq!(changed.applied.len(), 1);
    assert_eq!(changed.applied[0].target, method("Document.rename"));
    assert_eq!(changed.applied[0].from, PermissionState::Ask);
}

#[tokio::test]
async fn a_store_failure_changes_nothing_and_says_so() {
    let f = fixture();
    f.policies.fail();
    let error = f
        .change(vec![(kind(Kind::Delete), PermissionState::Deny)])
        .await
        .expect_err("store down");
    assert!(matches!(error, PermissionSettingsError::Unavailable(_)));
    assert_eq!(
        error.to_string(),
        "permissions could not be read or changed right now; nothing was changed. Try again later."
    );
}

#[test]
fn a_tighten_refused_by_the_store_asks_the_agent_to_look_again() {
    let error = PermissionSettingsError::from(PermissionsError::NotStricter {
        target: kind(Kind::Send),
        state: PermissionState::Ask,
    });
    assert_eq!(
        invalid(error),
        "kind send: ask is looser than its current state; agents can only tighten. Permissions changed meanwhile; nothing was changed. Call ShowPermissions and try again."
    );
}

#[test]
fn results_serialize_as_camel_case() {
    let proposed = ProposedChange {
        target: entity("crm", Kind::Read),
        current: PermissionState::Ask,
        proposed: PermissionState::Allow,
        method_count: 7,
    };
    assert_eq!(
        serde_json::to_value(&proposed).expect("serialize"),
        serde_json::json!({
            "target": {"entity": "crm", "kind": "read"},
            "current": "ask",
            "proposed": "allow",
            "methodCount": 7,
        })
    );
}
