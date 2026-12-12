use super::{PropertyProbe, predicate};
use filter_ast::Expr;
use item_filters::ast::properties::{
    EntityRefId, PropertiesLiteral, PropertyEntityType, PropertyMatchValue,
};
use uuid::{Uuid, uuid};

const STATUS: Uuid = uuid!("00000001-0000-0000-0000-000000000002");
const PRIORITY: Uuid = uuid!("00000001-0000-0000-0000-000000000003");
const NOT_STARTED: Uuid = uuid!("00000001-0000-0000-0002-000000000001");
const IN_PROGRESS: Uuid = uuid!("00000001-0000-0000-0002-000000000002");
const BLOCKED: Uuid = uuid!("00000001-0000-0000-0002-000000000003");
const LOW: Uuid = uuid!("00000001-0000-0000-0003-000000000001");

fn option(
    definition: Uuid,
    entity_type: Option<PropertyEntityType>,
    id: Uuid,
) -> Expr<PropertiesLiteral> {
    Expr::val(PropertiesLiteral {
        property_definition_id: definition,
        entity_type,
        value: PropertyMatchValue::SelectOption(id),
    })
}

fn status(id: Uuid) -> Expr<PropertiesLiteral> {
    option(STATUS, None, id)
}

/// The SQL with whitespace runs collapsed, to compare shapes.
fn squash(sql: &str) -> String {
    sql.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An option probe: the candidate's row read by its key behind a fence, then
/// its value tested, so no value index can answer the test.
fn exists(entity_type: &str, definition: Uuid, value: &str) -> String {
    probe(
        entity_type,
        definition,
        &format!("ep_prop.values->'value' {value}"),
    )
}

/// A Status option probe: a system option also matches its catalog copies.
fn status_exists(entity_type: &str, options: &[Uuid]) -> String {
    let options = options
        .iter()
        .map(|id| format!("'{id}'"))
        .collect::<Vec<_>>()
        .join(", ");
    probe(
        entity_type,
        STATUS,
        &format!(
            "(ep_prop.values->'value' ?| ARRAY[{options}]::text[] OR ep_prop.status_source_option_id = ANY(ARRAY[{options}]::uuid[]))"
        ),
    )
}

fn probe(entity_type: &str, definition: Uuid, predicate: &str) -> String {
    squash(&format!(
        "EXISTS ( SELECT 1 FROM ( SELECT ep_prop.values, ep_prop.status_source_option_id, ep_prop.status_option_group FROM entity_properties ep_prop WHERE ep_prop.entity_id = d.id {entity_type} AND ep_prop.property_definition_id = '{definition}' OFFSET 0 ) ep_prop WHERE {predicate} OFFSET 0 )"
    ))
}

#[test]
fn options_of_one_definition_share_one_exists() {
    let expr = Expr::or(
        status(BLOCKED),
        Expr::or(status(NOT_STARTED), status(IN_PROGRESS)),
    );
    assert_eq!(
        squash(&predicate(&expr, "d.id", PropertyProbe::Planned)),
        status_exists("", &[NOT_STARTED, IN_PROGRESS, BLOCKED])
    );
}

#[test]
fn a_lone_option_keeps_its_key_test() {
    // Fenced on a planned arm too: as a semi-join it read every task holding
    // the option.
    assert_eq!(
        squash(&predicate(&status(BLOCKED), "d.id", PropertyProbe::Planned)),
        status_exists("", &[BLOCKED])
    );
}

#[test]
fn a_repeated_option_keeps_its_key_test() {
    let expr = Expr::or(status(BLOCKED), status(BLOCKED));
    assert_eq!(
        squash(&predicate(&expr, "d.id", PropertyProbe::Planned)),
        status_exists("", &[BLOCKED])
    );
}

#[test]
fn options_group_by_definition_and_entity_type() {
    let task = Some(PropertyEntityType::Task);
    let expr = Expr::or(
        Expr::or(status(BLOCKED), option(PRIORITY, None, LOW)),
        Expr::or(
            option(STATUS, task, NOT_STARTED),
            Expr::or(status(IN_PROGRESS), option(STATUS, task, IN_PROGRESS)),
        ),
    );
    assert_eq!(
        squash(&predicate(&expr, "d.id", PropertyProbe::Planned)),
        format!(
            "({} OR {} OR {})",
            status_exists("", &[IN_PROGRESS, BLOCKED]),
            status_exists(
                "AND ep_prop.entity_type = 'TASK'",
                &[NOT_STARTED, IN_PROGRESS]
            ),
            exists("", PRIORITY, &format!("? '{LOW}'")),
        )
    );
}

#[test]
fn negation_and_conjunction_close_the_or_region() {
    let not_both = Expr::is_not(Expr::or(status(BLOCKED), status(NOT_STARTED)));
    assert_eq!(
        squash(&predicate(&not_both, "d.id", PropertyProbe::Planned)),
        format!("(NOT {})", status_exists("", &[NOT_STARTED, BLOCKED]))
    );
    let split = Expr::or(
        Expr::and(status(BLOCKED), option(PRIORITY, None, LOW)),
        status(NOT_STARTED),
    );
    assert_eq!(
        squash(&predicate(&split, "d.id", PropertyProbe::Planned)),
        format!(
            "(({} AND {}) OR {})",
            status_exists("", &[BLOCKED]),
            exists("", PRIORITY, &format!("? '{LOW}'")),
            status_exists("", &[NOT_STARTED]),
        )
    );
}

#[test]
fn per_candidate_probes_fence_every_exists() {
    let expr = Expr::or(
        Expr::or(status(BLOCKED), status(NOT_STARTED)),
        option(PRIORITY, None, LOW),
    );
    let planned = squash(&predicate(&expr, "d.id", PropertyProbe::Planned));
    let fenced = squash(&predicate(&expr, "d.id", PropertyProbe::PerCandidate));
    // Options are fenced on every arm, the `?|` test and the lone option alike.
    assert_eq!(planned.matches(") ep_prop WHERE").count(), 2);
    assert_eq!(fenced.matches("EXISTS").count(), 2);
    assert_eq!(fenced, planned);
}

#[test]
fn per_candidate_probes_fence_references_only_when_asked() {
    let assignee = Expr::val(PropertiesLiteral {
        property_definition_id: uuid!("00000001-0000-0000-0000-000000000001"),
        entity_type: None,
        value: PropertyMatchValue::EntityRef(
            EntityRefId::new("macro|someone@example.com".to_owned()).expect("entity ref"),
        ),
    });
    let planned = squash(&predicate(&assignee, "d.id", PropertyProbe::Planned));
    let fenced = squash(&predicate(&assignee, "d.id", PropertyProbe::PerCandidate));
    // A reference names the viewer's own rows, so a broad arm may still be
    // planned from them.
    assert!(!planned.contains("OFFSET 0"));
    assert!(fenced.ends_with("OFFSET 0 )"));
}
