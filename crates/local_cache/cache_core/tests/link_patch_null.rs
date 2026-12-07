//! Optional null parents do not invalidate mutations; malformed shapes still do.

use cache_core::link_patch::{
    LinkOperation, LinkPatchError, LinkPathSegment, OptimisticLinkPatch, RecordRoot,
    apply_link_patches,
};
use cache_core::value::{CacheValue, EntityKey, Record};
use std::collections::{BTreeMap, HashMap};

fn patch() -> OptimisticLinkPatch {
    OptimisticLinkPatch {
        query: "query { user { emailThread { messages { id } } } }".into(),
        record_root: None,
        operation_name: None,
        variables_json: "{}".into(),
        path: ["user", "emailThread", "messages"]
            .into_iter()
            .map(|field| LinkPathSegment::Field {
                field: field.into(),
            })
            .collect(),
        operation: LinkOperation::Remove {
            entity_key: EntityKey("GraphqlSoupEmailMessage:draft".into()),
        },
    }
}

fn records(thread: CacheValue) -> HashMap<EntityKey<'static>, Record> {
    HashMap::from([(
        EntityKey::root(),
        Record {
            fields: BTreeMap::from([(
                "user".into(),
                CacheValue::Object(BTreeMap::from([("emailThread".into(), thread)])),
            )]),
        },
    )])
}

#[test]
fn strict_patch_skips_a_null_parent_without_inventing_a_thread() {
    let mut effective = records(CacheValue::Null);
    let before = effective.clone();
    let mut updates = BTreeMap::new();
    let applied = apply_link_patches(
        cache_core::meta::bundled_schema_ref(),
        &mut effective,
        &mut updates,
        &[patch()],
        false,
    )
    .unwrap();
    assert!(!applied);
    assert_eq!(effective, before);
    assert!(updates.is_empty());
}

#[test]
fn strict_query_patch_skips_an_uncached_normalized_relation() {
    let user = EntityKey("GraphqlUser:user".into());
    for user_record in [None, Some(Record::default())] {
        let mut effective = HashMap::from([(
            EntityKey::root(),
            Record {
                fields: BTreeMap::from([("user".into(), CacheValue::Ref(user.clone()))]),
            },
        )]);
        if let Some(record) = user_record {
            effective.insert(user.clone(), record);
        }
        let before = effective.clone();
        let mut updates = BTreeMap::new();
        let applied = apply_link_patches(
            cache_core::meta::bundled_schema_ref(),
            &mut effective,
            &mut updates,
            &[patch()],
            false,
        )
        .unwrap();
        assert!(!applied);
        assert_eq!(effective, before);
        assert!(updates.is_empty());
    }
}

#[test]
fn strict_patch_still_rejects_scalar_parents_and_null_target_lists() {
    for thread in [
        CacheValue::String("malformed thread".into()),
        CacheValue::Object(BTreeMap::from([("messages".into(), CacheValue::Null)])),
    ] {
        let mut effective = records(thread);
        let before = effective.clone();
        let mut updates = BTreeMap::new();
        assert_eq!(
            apply_link_patches(
                cache_core::meta::bundled_schema_ref(),
                &mut effective,
                &mut updates,
                &[patch()],
                false
            ),
            Err(LinkPatchError::WrongShape)
        );
        assert_eq!(effective, before);
        assert!(updates.is_empty());
    }
}

#[test]
fn strict_record_patch_rejects_missing_parents_and_fields_without_replay_opt_in() {
    let parent = EntityKey("GraphqlSoupEmailThread:thread".into());
    let patch = OptimisticLinkPatch {
        query: "fragment ThreadMessages on GraphqlSoupEmailThread { messages { id } }".into(),
        record_root: Some(RecordRoot {
            fragment_name: "ThreadMessages".into(),
            entity_key: parent.clone(),
        }),
        operation_name: None,
        variables_json: "{}".into(),
        path: vec![LinkPathSegment::Field {
            field: "messages".into(),
        }],
        operation: LinkOperation::Remove {
            entity_key: EntityKey("GraphqlSoupEmailMessage:draft".into()),
        },
    };
    for record in [
        None,
        Some(Record {
            fields: BTreeMap::from([("id".into(), CacheValue::String("thread".into()))]),
        }),
    ] {
        let mut effective = HashMap::new();
        if let Some(record) = record {
            effective.insert(parent.clone(), record);
        }
        let before = effective.clone();
        let mut updates = BTreeMap::new();
        let error = apply_link_patches(
            cache_core::meta::bundled_schema_ref(),
            &mut effective,
            &mut updates,
            std::slice::from_ref(&patch),
            false,
        )
        .unwrap_err();
        assert!(matches!(
            error,
            LinkPatchError::MissingParent(_) | LinkPatchError::MissingField { .. }
        ));
        assert_eq!(effective, before);
        assert!(updates.is_empty());
    }
}
