use std::str::FromStr;

use strum::IntoEnumIterator;

use super::*;

#[test]
fn a_sku_is_its_stored_name_and_its_kind_is_the_name_before_the_dot() {
    for sku in Sku::iter() {
        assert_eq!(Sku::from_str(sku.as_str()).unwrap(), sku);
        let kind: &str = sku.kind().into();
        assert_eq!(sku.as_str().split('.').next(), Some(kind), "{sku}");
    }
    assert_eq!(Sku::ComputerTimeStandard.as_str(), "computer.time.standard");
    assert!(Sku::from_str("computer.time.large").is_err());
}

#[test]
fn a_key_names_one_event() {
    let key = IdempotencyKey::new("computer:c-1:2026-12-01T10:00:00Z").unwrap();
    assert_eq!(key.event_id(), key.clone().event_id());
    assert_ne!(
        key.event_id(),
        IdempotencyKey::new("computer:c-1:other")
            .unwrap()
            .event_id()
    );
    assert!(IdempotencyKey::new("").is_err());
    assert!(IdempotencyKey::new("a\nb").is_err());
    assert!(IdempotencyKey::new(&"k".repeat(513)).is_err());
}

#[test]
fn pools_are_their_stored_names() {
    assert_eq!(Pool::from_str("teammate_bill").unwrap(), Pool::TeammateBill);
    assert!(Pool::from_str("ai_allowance").is_err());
    assert_eq!(Pool::from_str("absorbed").unwrap(), Pool::Absorbed);
    assert!(Pool::from_str("free").is_err());
    assert_eq!(<&str>::from(Pool::TeammateBill), "teammate_bill");
}
