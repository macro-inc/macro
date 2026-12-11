use proptest::prelude::*;

use super::*;

#[test]
fn raw_guard_emits_verbatim_when_clean_and_serializes_when_dirty() {
    let raw = XmlFragment::new("<item a=\"1\"  b=\"2\"><!-- untouched --></item>");
    let guard = RawGuard::new(raw.clone(), b"canonical-v1");

    assert!(!guard.is_dirty(b"canonical-v1"));
    let emitted = guard.emit(b"canonical-v1", || {
        panic!("serializer must not run when canonical bytes are unchanged")
    });
    assert_eq!(emitted, raw);

    assert!(guard.is_dirty(b"canonical-v2"));
    let updated = guard.emit(b"canonical-v2", || {
        XmlFragment::new("<item a=\"1\" b=\"3\"/>")
    });
    assert_eq!(updated.as_str(), "<item a=\"1\" b=\"3\"/>");
}

proptest! {
    #[test]
    fn prop_raw_guard_clean_vs_dirty(
        raw_text in "[a-zA-Z0-9 <>=\"'/]{0,64}",
        canonical_a in prop::collection::vec(any::<u8>(), 0..128),
        canonical_b in prop::collection::vec(any::<u8>(), 0..128),
    ) {
        let raw = XmlFragment::new(raw_text);
        let guard = RawGuard::new(raw.clone(), &canonical_a);
        prop_assert!(!guard.is_dirty(&canonical_a));
        prop_assert_eq!(guard.emit(&canonical_a, || XmlFragment::new("changed")), raw.clone());

        if canonical_a != canonical_b {
            prop_assert!(guard.is_dirty(&canonical_b));
            let res = guard.emit(&canonical_b, || XmlFragment::new("rewritten"));
            prop_assert_eq!(res.as_str(), "rewritten");
        }
    }
}
