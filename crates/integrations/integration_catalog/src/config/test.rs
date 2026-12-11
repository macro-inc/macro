use super::*;

#[test]
fn a_kms_key_signs_everywhere() {
    let key = signing_key(Environment::Production, Some("key".into()), None, None).unwrap();
    assert!(matches!(key, SigningKey::Kms { key_id } if key_id == "key"));
}

#[test]
fn a_pem_signs_only_on_a_local_stack() {
    let local = signing_key(
        Environment::Local,
        None,
        Some("kid".into()),
        Some("a\\nb".into()),
    )
    .unwrap();
    assert!(matches!(local, SigningKey::Pem { kid, pem } if kid == "kid" && pem == "a\nb"));

    let dev = signing_key(
        Environment::Develop,
        None,
        Some("kid".into()),
        Some("pem".into()),
    );
    assert!(dev.is_err());
}

#[test]
fn a_client_without_a_key_fails() {
    assert!(signing_key(Environment::Local, None, None, None).is_err());
}

#[test]
fn listed_key_ids_skip_blanks() {
    assert_eq!(key_ids(" a, ,b ,"), vec!["a".to_owned(), "b".to_owned()]);
}

#[test]
fn blank_values_are_unset() {
    assert_eq!(set(Some("  ")), None);
    assert_eq!(set(Some(" x ")), Some("x".to_owned()));
    assert_eq!(set(None), None);
}
