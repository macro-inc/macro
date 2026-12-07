//! A project's Referenced by keeps the rows the viewer can read, counting
//! only those toward its cap.

use super::*;
use crate::models::{MAX_REFERENCING_ROWS, ReferencingRow};
use crate::ports::DatabaseReferenceReads;
use databases_types::EntityKind;

const SPRING: &str = "0192c1a0-0000-7000-8000-000000000001";

fn row_in(database_id: DatabaseId) -> ReferencingRow {
    ReferencingRow {
        referenced_id: SPRING.into(),
        row_id: RowId::generate(),
        table_id: TableId::generate(),
        database_id,
        database_name: "Tracker".into(),
        title: None,
    }
}

#[tokio::test]
async fn rows_of_unreadable_databases_never_crowd_out_readable_ones() {
    let world: Shared = Arc::default();
    let hidden = DatabaseId::generate();
    let shared = DatabaseId::generate();
    {
        let mut world = world.lock().unwrap();
        // The index answers with every row of the hidden database first.
        world.references = (0..=MAX_REFERENCING_ROWS)
            .map(|_| row_in(hidden))
            .chain((0..=MAX_REFERENCING_ROWS).map(|_| row_in(shared)))
            .collect();
        world
            .grants
            .insert(VIEWER.into(), vec![(shared, AccessLevel::View)]);
    }

    let listed = service(&world)
        .rows_referencing(&viewer(VIEWER), EntityKind::Initiative, &[SPRING.into()])
        .await
        .unwrap();
    assert_eq!(listed.len(), MAX_REFERENCING_ROWS);
    assert!(listed.iter().all(|row| row.database_id == shared));

    let stranger = service(&world)
        .rows_referencing(&viewer(STRANGER), EntityKind::Initiative, &[SPRING.into()])
        .await
        .unwrap();
    assert_eq!(stranger, vec![]);
}
