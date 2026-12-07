use crate::core::label::{Label, LabelError};

#[test]
fn a_label_is_a_bounded_key_and_a_value() {
    let label: Label = "profile=dev=x".parse().unwrap();
    assert_eq!(label.key(), "profile");
    assert_eq!(label.value(), "dev=x");

    assert_eq!(
        "novalue".parse::<Label>(),
        Err(LabelError::NotKeyValue("novalue".to_string()))
    );
    assert_eq!(
        "Key=v".parse::<Label>(),
        Err(LabelError::Key("Key".to_string()))
    );
    assert_eq!(
        format!("k={}", "x".repeat(257)).parse::<Label>(),
        Err(LabelError::ValueTooLong("k".to_string()))
    );
}
