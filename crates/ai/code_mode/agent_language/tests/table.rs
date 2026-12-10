//! The fixture tables load, and every generated table passes the loader.

#[path = "support/table_strategy.rs"]
mod table_strategy;

use agent_language::{Hint, KindTable, Lookup};
use proptest::prelude::*;

const SDK_TABLE: &str = include_str!("fixtures/tables/sdk.json");

const MINIMAL_TABLE: &str = include_str!("fixtures/tables/minimal.json");

#[test]
fn the_minimal_fixture_loads() {
    let table = KindTable::from_json(MINIMAL_TABLE).unwrap();
    assert!(table.warnings().is_empty());
}

#[test]
fn the_sdk_fixture_loads_with_the_members_the_examples_use() {
    let table = KindTable::from_json(SDK_TABLE).unwrap();
    assert!(table.warnings().is_empty(), "{:?}", table.warnings());

    let Lookup::Call(rename) = table.lookup("Task", "rename") else {
        panic!("Task.rename is a call");
    };
    assert_eq!(rename.hint, Some(Hint::Write));
    assert_eq!(rename.declared_in.as_deref(), Some("Document"));

    let Lookup::Prop(display_name) = table.lookup("PropertyDefinition", "displayName") else {
        panic!("PropertyDefinition.displayName is a getter");
    };
    assert!(display_name.request);
    assert_eq!(
        display_name.kind,
        sdk_catalog::Kind::Promise(Box::new(sdk_catalog::Kind::Data))
    );

    assert_eq!(table.lookup("macro", "_client"), Lookup::Hidden);
    assert_eq!(table.lookup("Task", "client"), Lookup::Hidden);
    assert_eq!(table.lookup("Task", "secret"), Lookup::Absent);
    assert!(
        table
            .data()
            .images
            .iter()
            .any(|image| image == "CanvasRenderImage")
    );
    assert!(
        table
            .data()
            .error_fields
            .iter()
            .any(|field| field == "status")
    );
}

proptest! {
    #[test]
    fn every_generated_table_loads(generated in table_strategy::generated_table()) {
        let table = KindTable::from_json(&generated.text());
        prop_assert!(table.is_ok(), "{:?}\n{}", table.err(), generated.text());
    }
}
