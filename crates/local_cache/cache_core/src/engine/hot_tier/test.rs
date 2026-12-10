use super::*;

fn key(id: &str) -> EntityKey<'static> {
    EntityKey::entity("Thing", &[id])
}

/// A record with one string field of `len` bytes.
fn record(len: usize) -> Record {
    let mut record = Record::default();
    record
        .fields
        .insert("body".to_owned(), CacheValue::String("x".repeat(len)));
    record
}

fn tier(capacity: usize, budget: usize) -> HotTier {
    HotTier::new(NonZeroUsize::new(capacity).unwrap(), budget)
}

#[test]
fn evicts_least_recently_used_records_until_within_the_byte_budget() {
    let weight = record_weight(&key("a"), &record(1_000));
    let mut hot = tier(100, weight * 2);
    hot.put(key("a"), record(1_000));
    hot.put(key("b"), record(1_000));
    // Reading `a` makes `b` the least recently used.
    assert!(hot.get(&key("a")).is_some());
    hot.put(key("c"), record(1_000));

    assert!(hot.contains(&key("a")));
    assert!(!hot.contains(&key("b")));
    assert!(hot.contains(&key("c")));
    assert_eq!(hot.bytes(), weight * 2);
}

#[test]
fn one_heavy_record_evicts_as_many_light_ones_as_it_needs() {
    let light = record_weight(&key("a"), &record(10));
    let heavy = record_weight(&key("big"), &record(10 * light));
    let mut hot = tier(100, heavy + light);
    for id in ["a", "b", "c", "d", "e"] {
        hot.put(key(id), record(10));
    }
    hot.put(key("big"), record(10 * light));

    assert!(hot.contains(&key("big")));
    assert!(hot.len() < 6);
    assert!(hot.bytes() <= heavy + light);
}

#[test]
fn still_bounds_the_record_count() {
    let mut hot = tier(2, usize::MAX);
    for id in ["a", "b", "c"] {
        hot.put(key(id), record(10));
    }

    assert_eq!(hot.len(), 2);
    assert!(!hot.contains(&key("a")));
    assert_eq!(
        hot.bytes(),
        record_weight(&key("b"), &record(10)) + record_weight(&key("c"), &record(10))
    );
}

#[test]
fn a_record_heavier_than_the_budget_is_not_kept_nor_its_older_copy() {
    let small = record_weight(&key("a"), &record(10));
    let mut hot = tier(100, small * 4);
    hot.put(key("a"), record(10));
    hot.put(key("b"), record(10));
    hot.put(key("a"), record(small * 8));

    assert!(!hot.contains(&key("a")));
    assert!(hot.contains(&key("b")));
    assert_eq!(hot.bytes(), small);
}

#[test]
fn replacing_pop_and_clear_keep_the_byte_count_exact() {
    let mut hot = tier(100, usize::MAX);
    hot.put(key("a"), record(10));
    hot.put(key("a"), record(500));
    assert_eq!(hot.bytes(), record_weight(&key("a"), &record(500)));

    hot.put(key("b"), record(20));
    assert_eq!(hot.pop(&key("a")), Some(record(500)));
    assert_eq!(hot.bytes(), record_weight(&key("b"), &record(20)));

    hot.clear();
    assert_eq!((hot.len(), hot.bytes()), (0, 0));
}

#[test]
fn lowering_the_budget_evicts_what_no_longer_fits() {
    let weight = record_weight(&key("a"), &record(100));
    let mut hot = tier(100, usize::MAX);
    for id in ["a", "b", "c"] {
        hot.put(key(id), record(100));
    }
    hot.set_budget(weight);

    assert_eq!(hot.len(), 1);
    assert!(hot.contains(&key("c")));
}

#[test]
fn weighs_what_nested_values_own() {
    let flat = record(0);
    let mut nested = record(0);
    nested.fields.insert(
        "members".to_owned(),
        CacheValue::List(
            (0..100)
                .map(|n| CacheValue::Ref(EntityKey::entity("User", &[&format!("user-{n:04}")])))
                .collect(),
        ),
    );
    let difference = record_weight(&key("a"), &nested) - record_weight(&key("a"), &flat);
    // A hundred 32-byte list slots and a hundred 16-byte keys, at least.
    assert!(difference >= 100 * (32 + 16), "{difference}");
}
