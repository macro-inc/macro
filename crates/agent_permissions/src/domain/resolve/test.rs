use chrono::{TimeZone, Utc};

use super::*;
use crate::domain::model::{CatalogEntity, CatalogMethod, EntityName};
use crate::outbound::memory_catalog::MemoryCatalog;

/// tasks: tasks.list (read), tasks.create, Task.rename (write), Task.delete
/// (delete); crm: crm.list (read), CrmRecord.update (write); messages:
/// messages.send (send).
pub(crate) fn catalog() -> MemoryCatalog {
    let entity = |name: &str, methods: &[(&str, Kind)]| CatalogEntity {
        entity: EntityName::parse(name).unwrap(),
        label: name.to_owned(),
        description: format!("{name} description"),
        methods: methods
            .iter()
            .map(|(method, kind)| CatalogMethod {
                method: MethodKey::parse(method).unwrap(),
                kind: *kind,
                summary: format!("{method} summary"),
            })
            .collect(),
    };
    MemoryCatalog::new(vec![
        entity(
            "tasks",
            &[
                ("tasks.list", Kind::Read),
                ("tasks.create", Kind::Write),
                ("Task.rename", Kind::Write),
                ("Task.delete", Kind::Delete),
            ],
        ),
        entity(
            "crm",
            &[("crm.list", Kind::Read), ("CrmRecord.update", Kind::Write)],
        ),
        entity("messages", &[("messages.send", Kind::Send)]),
    ])
    .unwrap()
}

pub(crate) fn kind(kind: Kind) -> Target {
    Target::Kind { kind }
}

pub(crate) fn entity_kind(entity: &str, kind: Kind) -> Target {
    Target::EntityKind {
        entity: EntityName::parse(entity).unwrap(),
        kind,
    }
}

pub(crate) fn method(method: &str) -> Target {
    Target::Method {
        method: MethodKey::parse(method).unwrap(),
    }
}

fn entry(target: Target, state: PermissionState) -> PolicyEntry {
    PolicyEntry {
        target,
        state,
        set_by: SetBy::Person,
        updated_at: Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap(),
    }
}

fn session_entry(method: &str, state: PermissionState) -> SessionEntry {
    SessionEntry {
        method: MethodKey::parse(method).unwrap(),
        state,
    }
}

fn resolve(
    entries: &[PolicyEntry],
    session: &[SessionEntry],
    method: &str,
) -> (PermissionState, MatchedLevel) {
    let resolution = resolve_method(&catalog(), &PolicyIndex::new(entries), session, method);
    assert_eq!(resolution.method, method);
    (resolution.state, resolution.matched)
}

#[test]
fn nothing_set_resolves_to_the_constant() {
    assert_eq!(
        resolve(&[], &[], "Task.delete"),
        (PermissionState::Allow, MatchedLevel::Default)
    );
}

#[test]
fn each_level_decides_when_it_is_the_most_specific_set() {
    let entries = [
        entry(kind(Kind::Write), PermissionState::Ask),
        entry(entity_kind("crm", Kind::Write), PermissionState::Deny),
        entry(method("Task.rename"), PermissionState::Allow),
    ];
    let session = [session_entry("tasks.create", PermissionState::Allow)];

    assert_eq!(
        resolve(&entries, &session, "tasks.create"),
        (PermissionState::Allow, MatchedLevel::Session)
    );
    assert_eq!(
        resolve(&entries, &session, "Task.rename"),
        (PermissionState::Allow, MatchedLevel::Method)
    );
    assert_eq!(
        resolve(&entries, &session, "CrmRecord.update"),
        (PermissionState::Deny, MatchedLevel::EntityKind)
    );
    // tasks has no write entry of its own: the kind decides.
    assert_eq!(
        resolve(&entries, &[], "tasks.create"),
        (PermissionState::Ask, MatchedLevel::Kind)
    );
    // Nothing covers reads.
    assert_eq!(
        resolve(&entries, &session, "crm.list"),
        (PermissionState::Allow, MatchedLevel::Default)
    );
}

#[test]
fn a_more_specific_level_wins_even_when_looser() {
    let entries = [
        entry(kind(Kind::Send), PermissionState::Deny),
        entry(entity_kind("messages", Kind::Send), PermissionState::Ask),
    ];
    assert_eq!(
        resolve(&entries, &[], "messages.send"),
        (PermissionState::Ask, MatchedLevel::EntityKind)
    );

    let entries = [
        entry(entity_kind("messages", Kind::Send), PermissionState::Deny),
        entry(method("messages.send"), PermissionState::Allow),
    ];
    assert_eq!(
        resolve(&entries, &[], "messages.send"),
        (PermissionState::Allow, MatchedLevel::Method)
    );

    // A session allow outranks a policy deny on the method itself.
    let entries = [entry(method("messages.send"), PermissionState::Deny)];
    let session = [session_entry("messages.send", PermissionState::Allow)];
    assert_eq!(
        resolve(&entries, &session, "messages.send"),
        (PermissionState::Allow, MatchedLevel::Session)
    );
}

#[test]
fn an_entity_entry_covers_only_its_own_kind_and_entity() {
    let entries = [entry(
        entity_kind("tasks", Kind::Write),
        PermissionState::Deny,
    )];
    assert_eq!(
        resolve(&entries, &[], "tasks.list"),
        (PermissionState::Allow, MatchedLevel::Default)
    );
    assert_eq!(
        resolve(&entries, &[], "CrmRecord.update"),
        (PermissionState::Allow, MatchedLevel::Default)
    );
    assert_eq!(
        resolve(&entries, &[], "Task.rename"),
        (PermissionState::Deny, MatchedLevel::EntityKind)
    );
}

#[test]
fn an_unknown_method_is_denied_whatever_is_set() {
    let entries = [
        entry(kind(Kind::Write), PermissionState::Allow),
        entry(method("Task.archive"), PermissionState::Allow),
    ];
    let session = [session_entry("Task.archive", PermissionState::Allow)];

    for method in ["Task.archive", "fetch", "macro._client.get", ""] {
        assert_eq!(
            resolve(&entries, &session, method),
            (PermissionState::Deny, MatchedLevel::UnknownMethod),
            "{method}"
        );
    }
}

fn changes(set: &[(Target, PermissionState)], clear: &[Target]) -> EntryChanges {
    EntryChanges {
        set: set
            .iter()
            .map(|(target, state)| EntrySet {
                target: target.clone(),
                state: *state,
            })
            .collect(),
        clear: clear.to_vec(),
    }
}

#[test]
fn a_person_may_loosen_and_clear() {
    let entries = [
        entry(kind(Kind::Send), PermissionState::Deny),
        entry(method("Task.delete"), PermissionState::Deny),
    ];
    let writes = plan_writes(
        &catalog(),
        &entries,
        &changes(
            &[(kind(Kind::Send), PermissionState::Allow)],
            &[method("Task.delete")],
        ),
        SetBy::Person,
    )
    .unwrap();
    assert_eq!(
        writes,
        vec![
            EntryWrite::Set {
                target: kind(Kind::Send),
                state: PermissionState::Allow
            },
            EntryWrite::Clear(method("Task.delete")),
        ]
    );
}

#[test]
fn an_agent_may_only_move_toward_deny() {
    let entries = [entry(method("Task.rename"), PermissionState::Ask)];

    // allow -> ask, ask -> deny: tightening.
    let writes = plan_writes(
        &catalog(),
        &entries,
        &changes(
            &[
                (kind(Kind::Send), PermissionState::Ask),
                (method("Task.rename"), PermissionState::Deny),
            ],
            &[],
        ),
        SetBy::Agent,
    )
    .unwrap();
    assert_eq!(writes.len(), 2);

    // ask -> allow: loosening.
    let refused = plan_writes(
        &catalog(),
        &entries,
        &changes(&[(method("Task.rename"), PermissionState::Allow)], &[]),
        SetBy::Agent,
    );
    assert!(matches!(
        refused,
        Err(PermissionError::WouldLoosen(targets)) if targets == vec![method("Task.rename")]
    ));
}

#[test]
fn an_agent_cant_loosen_through_a_more_specific_entry() {
    // send is deny: an agent's ask on one send method, or on one entity's
    // sends, would let that method be asked about instead of refused.
    let entries = [entry(kind(Kind::Send), PermissionState::Deny)];
    for target in [method("messages.send"), entity_kind("messages", Kind::Send)] {
        let refused = plan_writes(
            &catalog(),
            &entries,
            &changes(&[(target.clone(), PermissionState::Ask)], &[]),
            SetBy::Agent,
        );
        assert!(
            matches!(&refused, Err(PermissionError::WouldLoosen(targets)) if *targets == vec![target.clone()]),
            "{target:?}: {refused:?}"
        );
    }

    // tasks write is deny through its entity entry; a method entry beneath it
    // at ask loosens, at deny doesn't.
    let entries = [entry(
        entity_kind("tasks", Kind::Write),
        PermissionState::Deny,
    )];
    assert!(matches!(
        plan_writes(
            &catalog(),
            &entries,
            &changes(&[(method("Task.rename"), PermissionState::Ask)], &[]),
            SetBy::Agent,
        ),
        Err(PermissionError::WouldLoosen(_))
    ));
    assert!(
        plan_writes(
            &catalog(),
            &entries,
            &changes(&[(method("Task.rename"), PermissionState::Deny)], &[]),
            SetBy::Agent,
        )
        .is_ok()
    );
}

#[test]
fn an_agent_cant_clear() {
    let entries = [entry(method("Task.rename"), PermissionState::Allow)];
    let refused = plan_writes(
        &catalog(),
        &entries,
        &changes(&[], &[method("Task.rename")]),
        SetBy::Agent,
    );
    assert!(matches!(refused, Err(PermissionError::NeedsPerson)));
}

#[test]
fn setting_what_is_already_set_writes_nothing() {
    let entries = [entry(method("Task.rename"), PermissionState::Deny)];
    let writes = plan_writes(
        &catalog(),
        &entries,
        &changes(
            &[(method("Task.rename"), PermissionState::Deny)],
            &[method("Task.delete")],
        ),
        SetBy::Person,
    )
    .unwrap();
    assert_eq!(writes, Vec::new());
}

#[test]
fn changes_naming_what_the_sdk_lacks_are_refused() {
    let refused = validate_changes(
        &catalog(),
        &changes(
            &[
                (method("Task.archive"), PermissionState::Deny),
                (entity_kind("calendar", Kind::Read), PermissionState::Deny),
                (kind(Kind::Read), PermissionState::Deny),
            ],
            &[],
        ),
    );
    assert!(matches!(
        refused,
        Err(PermissionError::UnknownTarget(targets))
            if targets == vec![method("Task.archive"), entity_kind("calendar", Kind::Read)]
    ));

    // A stale entry can still be cleared.
    assert!(validate_changes(&catalog(), &changes(&[], &[method("Task.archive")])).is_ok());
}

#[test]
fn a_target_changed_twice_or_no_change_is_invalid() {
    let twice = changes(
        &[(method("Task.rename"), PermissionState::Deny)],
        &[method("Task.rename")],
    );
    assert!(matches!(
        validate_changes(&catalog(), &twice),
        Err(PermissionError::Invalid(_))
    ));
    assert!(matches!(
        validate_changes(&catalog(), &EntryChanges::default()),
        Err(PermissionError::Invalid(_))
    ));
}
