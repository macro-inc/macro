//! Section 6: every row of the attack catalog, asserting its rejection code
//! or its report.
//!
//! Each case runs twice: against the hand-kept fixture table and against the
//! table generated from the SDK this build bundles, so an attack the fixture
//! catches but the real SDK's table lets through fails here.

/// The fixture table (`tests/fixtures/tables/sdk.json`).
mod fixture {
    fn table() -> &'static agent_language::KindTable {
        static TABLE: std::sync::LazyLock<agent_language::KindTable> =
            std::sync::LazyLock::new(|| {
                agent_language::KindTable::from_json(include_str!("fixtures/tables/sdk.json"))
                    .unwrap()
            });
        &TABLE
    }

    include!("attacks/cases.rs");
}

/// The table generated from the bundled SDK (`sdk_catalog::embedded`).
mod embedded {
    fn table() -> &'static agent_language::KindTable {
        sdk_catalog::embedded().unwrap()
    }

    include!("attacks/cases.rs");
}

/// Where the fixture and the bundled SDK's table both describe a receiver's
/// member, they describe it the same way, so the fixture stays a faithful
/// slice of the real table.
#[test]
fn the_fixture_agrees_with_the_bundled_table_where_they_overlap() {
    let fixture =
        agent_language::KindTable::from_json(include_str!("fixtures/tables/sdk.json")).unwrap();
    let embedded = sdk_catalog::embedded().unwrap();
    let fixture = serde_json::to_value(&fixture.data().receivers).unwrap();
    let embedded = serde_json::to_value(&embedded.data().receivers).unwrap();
    let mut compared = 0;
    let mut differ = Vec::new();
    for (receiver, entry) in fixture.as_object().unwrap() {
        let Some(real) = embedded.get(receiver) else {
            continue;
        };
        for (member, kind) in entry["members"].as_object().unwrap() {
            let Some(real_kind) = real["members"].get(member) else {
                continue;
            };
            compared += 1;
            // Summaries are prose for people; the analysis reads the rest.
            let (kind, real_kind) = (without_summary(kind), without_summary(real_kind));
            if kind != real_kind {
                differ.push(format!(
                    "{receiver}.{member}: fixture {kind} / bundled {real_kind}"
                ));
            }
        }
    }
    assert!(compared > 50, "only {compared} members overlap");
    assert!(
        differ.is_empty(),
        "{} differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

/// A member's kind without its `summary` (prose for people, not analysis).
fn without_summary(kind: &serde_json::Value) -> serde_json::Value {
    let mut kind = kind.clone();
    for shape in ["call", "prop"] {
        if let Some(object) = kind
            .get_mut(shape)
            .and_then(serde_json::Value::as_object_mut)
        {
            object.remove("summary");
        }
    }
    kind
}
