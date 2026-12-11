use super::*;

/// The ids depend on nothing but the seed and the document's name: two
/// signups, even by the same account, get unrelated ids, and the names alone
/// give nothing away.
#[test]
fn ids_differ_between_seeds_and_between_documents() {
    let first = uuid::Uuid::new_v4();
    let second = uuid::Uuid::new_v4();
    let names = STARTER_TASKS
        .iter()
        .map(|task| task.name)
        .chain([HOW_TO_GUIDE_NAME]);
    let mut ids = std::collections::HashSet::new();
    for name in names {
        assert!(ids.insert(starter_doc_id(&first, name)), "{name}");
        assert!(ids.insert(starter_doc_id(&second, name)), "{name}");
    }
    assert_eq!(ids.len(), 2 * (STARTER_TASKS.len() + 1));
}
