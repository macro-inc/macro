use serde_json::json;
use uuid::Uuid;

use crate::domain::models::{
    CardBrand, CardExpiry, Error, ItemKind, SecretString, SecretValues, WriteItem,
};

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

#[test]
fn legacy_expiry_text_reads_as_year_and_month() {
    for (text, expected) in [
        ("12/30", Some((2030, 12))),
        ("12/2030", Some((2030, 12))),
        ("1/28", Some((2028, 1))),
        ("05/2027", Some((2027, 5))),
        (" 12 / 30 ", Some((2030, 12))),
        ("12-30", Some((2030, 12))),
        ("12.2030", Some((2030, 12))),
        ("12 30", Some((2030, 12))),
        ("2030-12", Some((2030, 12))),
        ("2030-1", Some((2030, 1))),
        ("13/30", None),
        ("00/30", None),
        ("12/1999", None),
        ("12/3", None),
        ("05/", None),
        ("/2028", None),
        ("12/30/1", None),
        ("Dec 2030", None),
        ("", None),
    ] {
        let parsed = CardExpiry::parse_legacy(text)
            .map(|expiry| (u16::from(expiry.year), u8::from(expiry.month)));
        assert_eq!(parsed, expected, "{text:?}");
    }
}

#[test]
fn a_legacy_expires_field_becomes_the_card_expiry() {
    let mut values: SecretValues = serde_json::from_value(json!({
        "username": "",
        "password": "",
        "notes": "",
        "fields": [
            {"label": "Security code", "value": "123"},
            {"label": "expires ", "value": "12/30"},
        ],
    }))
    .unwrap();

    CardExpiry::adopt_legacy(&mut values);

    assert_eq!(
        serde_json::to_value(&values).unwrap(),
        json!({
            "username": "",
            "password": "",
            "notes": "",
            "fields": [{"label": "Security code", "value": "123"}],
            "cardExpiry": {"year": 2030, "month": 12},
        })
    );
}

#[test]
fn an_unreadable_legacy_expiry_stays_a_field() {
    let mut values: SecretValues = serde_json::from_value(json!({
        "username": "",
        "password": "",
        "notes": "",
        "fields": [{"label": "Expires", "value": "sometime next year"}],
    }))
    .unwrap();

    CardExpiry::adopt_legacy(&mut values);

    assert!(values.card_expiry.is_none());
    assert_eq!(values.fields[0].value.0, "sometime next year");
}

#[test]
fn a_typed_expiry_wins_over_a_legacy_field() {
    let mut values: SecretValues = serde_json::from_value(json!({
        "username": "",
        "password": "",
        "notes": "",
        "fields": [{"label": "Expires", "value": "01/29"}],
        "cardExpiry": {"year": 2030, "month": 12},
    }))
    .unwrap();

    CardExpiry::adopt_legacy(&mut values);

    assert_eq!(values.fields.len(), 1);
    assert_eq!(
        serde_json::to_value(&values).unwrap()["cardExpiry"],
        json!({"year": 2030, "month": 12})
    );
}

#[test]
fn a_card_number_names_its_network() {
    for (number, expected) in [
        ("4242424242424242", Some(CardBrand::Visa)),
        ("4242 4242 4242 4242", Some(CardBrand::Visa)),
        ("4026-0000-0000-0002", Some(CardBrand::Visa)),
        ("5555555555554444", Some(CardBrand::Mastercard)),
        ("2223003122003222", Some(CardBrand::Mastercard)),
        ("378282246310005", Some(CardBrand::AmericanExpress)),
        ("6011111111111117", Some(CardBrand::Discover)),
        ("30569309025904", Some(CardBrand::DinersClub)),
        ("3530111333300000", Some(CardBrand::Jcb)),
        ("6200000000000005", Some(CardBrand::UnionPay)),
        ("6759649826438453", Some(CardBrand::Maestro)),
        ("2200000000000004", Some(CardBrand::Mir)),
        ("5019717010103742", Some(CardBrand::Other)),
        // Prefix only: a mistyped check digit still names the network.
        ("4242424242424241", Some(CardBrand::Visa)),
        ("9999999999999999", None),
        ("", None),
        ("4242 abcd", None),
    ] {
        assert_eq!(
            CardBrand::detect(&SecretString(number.into())),
            expected,
            "{number}"
        );
    }
}
