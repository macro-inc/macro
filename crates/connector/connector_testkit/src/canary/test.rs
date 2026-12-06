use super::*;

#[test]
fn same_seed_same_canaries() {
    let (a, b) = (Canaries::new(7), Canaries::new(7));
    assert_eq!(a.mint("access"), b.mint("access"));
    assert_ne!(a.mint("access"), Canaries::new(8).mint("access"));
}

#[test]
fn canaries_are_unique_and_safe() {
    let c = Canaries::new(1);
    let minted: Vec<String> = (0..500).map(|i| c.mint(&format!("Key {i}"))).collect();
    let unique: std::collections::BTreeSet<_> = minted.iter().collect();
    assert_eq!(unique.len(), minted.len());
    assert!(minted.iter().all(|m| {
        m.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    }));
}

#[test]
fn finds_raw_and_base64_forms() {
    let c = Canaries::new(2);
    let secret = c.mint("password");
    assert_eq!(c.found_in(&format!("x{secret}y")), vec![secret.clone()]);
    for prefix in ["", "u:", "us:"] {
        let basic = STANDARD.encode(format!("{prefix}{secret}"));
        assert_eq!(
            c.found_in(&format!("Authorization: Basic {basic}")),
            vec![secret.clone()],
            "{prefix:?}"
        );
    }
    assert!(c.found_in("nothing here").is_empty());
}

#[test]
#[should_panic(expected = "leaked canary secrets")]
fn assert_absent_names_the_leak() {
    let c = Canaries::new(3);
    let s = c.mint("refresh");
    c.assert_absent("an event", &format!("Event {{ token: {s} }}"));
}
