use super::*;
use proptest::prelude::*;

fn obj(names: &[&str]) -> Kind {
    Kind::obj(names.iter().copied()).unwrap()
}

/// Every kind, built through the constructors, over a pool of three receivers.
fn any_kind() -> impl Strategy<Value = Kind> {
    let leaf = prop_oneof![
        Just(Kind::Nil),
        Just(Kind::Data),
        Just(Kind::Num),
        Just(Kind::Raw),
        Just(Kind::Empty),
        Just(Kind::Unknown),
        Just(Kind::Opaque),
        proptest::sample::subsequence(vec!["A", "B", "C"], 1..=3)
            .prop_map(|names| Kind::obj(names).unwrap()),
    ];

    leaf.prop_recursive(3, 24, 3, |inner| {
        prop_oneof![
            inner.clone().prop_map(Kind::list),
            proptest::collection::vec(inner.clone(), 1..3).prop_map(Kind::tuple),
            proptest::collection::btree_map("[ab]", inner.clone(), 1..3).prop_map(Kind::record),
            inner.clone().prop_map(Kind::promise),
            inner.prop_map(Kind::stream),
        ]
    })
}

#[test]
fn the_order_is_3_1s() {
    let task = obj(&["Task"]);
    let task_or_document = obj(&["Task", "Document"]);

    assert!(Kind::Nil.fits(&task));
    assert!(Kind::Num.fits(&Kind::Data));
    assert!(Kind::Data.fits(&Kind::Raw));
    assert!(Kind::Empty.fits(&Kind::Data));
    assert!(Kind::Empty.fits(&Kind::list(task.clone())));
    assert!(task.fits(&task_or_document));
    assert!(!task_or_document.fits(&task));
    assert!(Kind::promise(task.clone()).fits(&Kind::promise(task_or_document.clone())));

    // Containers are invariant.
    assert!(!Kind::list(task.clone()).fits(&Kind::list(task_or_document.clone())));
    assert!(!Kind::stream(task.clone()).fits(&Kind::stream(task_or_document.clone())));

    // Data is never an SDK object or a list of them.
    assert!(!Kind::Data.fits(&task));
    assert!(!Kind::Data.fits(&Kind::list(task)));
    assert!(!Kind::Empty.fits(&Kind::Num));
}

#[test]
fn the_join_is_3_1s() {
    let task = obj(&["Task"]);
    let channel = obj(&["Channel"]);

    assert_eq!(task.join(&channel), Some(obj(&["Channel", "Task"])));
    assert_eq!(Kind::Nil.join(&task), Some(task.clone()));
    assert_eq!(Kind::Num.join(&Kind::Data), Some(Kind::Data));
    assert_eq!(Kind::Num.join(&Kind::Empty), Some(Kind::Data));
    assert_eq!(
        Kind::Empty.join(&Kind::list(task.clone())),
        Some(Kind::list(task.clone()))
    );
    assert_eq!(
        Kind::promise(task.clone()).join(&Kind::promise(channel.clone())),
        Some(Kind::promise(obj(&["Channel", "Task"])))
    );
    assert_eq!(task.join(&Kind::Data), None);
    assert_eq!(Kind::list(task.clone()).join(&Kind::list(channel)), None);
    assert_eq!(Kind::list(task).join(&Kind::Data), None);
}

#[test]
fn containers_of_data_are_data() {
    assert_eq!(Kind::list(Kind::Num), Kind::Data);
    assert_eq!(Kind::list(Kind::Empty), Kind::Data);
    assert_eq!(Kind::tuple(vec![Kind::Data, Kind::Nil]), Kind::Data);
    assert_eq!(
        Kind::record([("id".to_string(), Kind::Data)].into_iter().collect()),
        Kind::Data
    );
    assert_eq!(Kind::obj(Vec::<&str>::new()), None);
}

proptest! {
    #[test]
    fn fits_is_reflexive(kind in any_kind()) {
        prop_assert!(kind.fits(&kind));
    }

    #[test]
    fn fits_is_antisymmetric(left in any_kind(), right in any_kind()) {
        if left.fits(&right) && right.fits(&left) {
            prop_assert_eq!(left, right);
        }
    }

    #[test]
    fn fits_is_transitive(a in any_kind(), b in any_kind(), c in any_kind()) {
        if a.fits(&b) && b.fits(&c) {
            prop_assert!(a.fits(&c));
        }
    }

    #[test]
    fn the_join_is_an_upper_bound_that_is_least(
        left in any_kind(),
        right in any_kind(),
        other in any_kind(),
    ) {
        match left.join(&right) {
            Some(join) => {
                prop_assert!(left.fits(&join));
                prop_assert!(right.fits(&join));

                // Any other upper bound lies above the join.
                if left.fits(&other) && right.fits(&other) {
                    prop_assert!(join.fits(&other), "{join} does not fit {other}");
                }
            }
            None => {
                // No upper bound exists at all.
                prop_assert!(!(left.fits(&other) && right.fits(&other)), "{other} bounds both");
            }
        }
    }

    #[test]
    fn the_join_is_commutative(left in any_kind(), right in any_kind()) {
        prop_assert_eq!(left.join(&right), right.join(&left));
    }

    #[test]
    fn containers_are_invariant(element in any_kind(), other in any_kind()) {
        if element != other {
            prop_assert!(!Kind::list(element.clone()).fits(&Kind::list(other.clone()))
                || Kind::list(element.clone()) == Kind::list(other.clone()));
            prop_assert!(!Kind::stream(element.clone()).fits(&Kind::stream(other.clone()))
                || Kind::stream(element.clone()) == Kind::stream(other.clone()));
            let left = Kind::tuple(vec![element.clone(), Kind::Opaque]);
            let right = Kind::tuple(vec![other.clone(), Kind::Opaque]);
            prop_assert!(!left.fits(&right) || left == right);
        }
    }
}
