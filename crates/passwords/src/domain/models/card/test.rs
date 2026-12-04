use serde_json::json;
use uuid::Uuid;

use crate::domain::models::{Error, ItemKind, SecretValues, WriteItem};

#[test]
fn values_saved_before_card_expiry_still_read() {
    let values: SecretValues = serde_json::from_value(json!({
        "username": "Ada Lovelace",
        "password": "4242424242424242",
        "notes": "",
        "fields": [{"label": "Expires", "value": "12/30"}],
    }))
    .unwrap();

    assert!(values.card_expiry.is_none());
    assert_eq!(values.fields[0].value.0, "12/30");
    assert!(
        !serde_json::to_value(&values)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("cardExpiry")
    );
}

#[test]
fn card_expiry_reads_and_writes_as_year_and_month() {
    let values: SecretValues = serde_json::from_value(json!({
        "username": "",
        "password": "",
        "notes": "",
        "fields": [],
        "cardExpiry": {"year": 2030, "month": 12},
    }))
    .unwrap();

    assert_eq!(
        serde_json::to_value(&values).unwrap()["cardExpiry"],
        json!({"year": 2030, "month": 12})
    );
}

#[test]
fn card_expiry_rejects_months_and_years_out_of_range() {
    for expiry in [
        json!({"year": 2030, "month": 0}),
        json!({"year": 2030, "month": 13}),
        json!({"year": 1999, "month": 1}),
        json!({"year": 2100, "month": 1}),
        json!({"year": 30, "month": 1}),
        json!({"year": 2030}),
    ] {
        let parsed = serde_json::from_value::<SecretValues>(json!({
            "username": "",
            "password": "",
            "notes": "",
            "fields": [],
            "cardExpiry": expiry,
        }));
        assert!(parsed.is_err(), "{expiry} was accepted");
    }
}

#[test]
fn only_a_card_may_carry_an_expiry() {
    for (kind, expected) in [
        (ItemKind::Card, Ok(())),
        (ItemKind::Login, Err(Error::Invalid)),
        (ItemKind::Identity, Err(Error::Invalid)),
    ] {
        let item = WriteItem {
            operation_id: Uuid::now_v7(),
            name: "Card".to_owned(),
            kind,
            url: None,
            folder_id: None,
            favorite: false,
            private: false,
            expected_version: None,
            values: serde_json::from_value(json!({
                "username": "",
                "password": "",
                "notes": "",
                "fields": [],
                "cardExpiry": {"year": 2030, "month": 12},
            }))
            .unwrap(),
        };
        assert_eq!(item.validate(), expected);
    }
}
