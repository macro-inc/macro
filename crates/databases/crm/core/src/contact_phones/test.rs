use super::*;

#[test]
fn typed_numbers_are_normalized_deduplicated_and_validated() {
    let phones = parse_contact_phones(
        &[
            "+1 (202) 555-0143".to_owned(),
            "+12025550143".to_owned(),
            "+1 202 555 0144".to_owned(),
        ],
        &[],
    )
    .unwrap();
    let phones: Vec<&str> = phones.iter().map(PhoneNumber::as_str).collect();
    assert_eq!(phones, ["+12025550143", "+12025550144"]);

    let error = parse_contact_phones(&["+12025550143".to_owned(), "202 555 0143".to_owned()], &[])
        .unwrap_err();
    assert!(
        matches!(&error, CrmError::InvalidRequest(message)
            if message.starts_with("Phone number 2 ") && !message.contains("555")),
        "{error}"
    );

    let mut too_many: Vec<String> = [
        "+12025550100",
        "+12025550101",
        "+12025550102",
        "+12025550103",
        "+12025550104",
        "+12025550105",
        "+12025550106",
        "+12025550107",
        "+12025550108",
        "+12025550109",
        "+12025550110",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    // The cap stops reading at the first number past it, so a huge request
    // costs no more than a full one.
    too_many.push("not a number".to_owned());
    assert!(
        matches!(&parse_contact_phones(&too_many, &[]),
            Err(CrmError::InvalidRequest(message)) if message.contains("at most")),
        "{:?}",
        parse_contact_phones(&too_many, &[])
    );
}

#[test]
fn merged_numbers_remain_editable_above_the_manual_add_limit() {
    let phones: Vec<String> = [
        "+12025550100",
        "+12025550101",
        "+12025550102",
        "+12025550103",
        "+12025550104",
        "+12025550105",
        "+12025550106",
        "+12025550107",
        "+12025550108",
        "+12025550109",
        "+12025550110",
        "+12025550111",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert!(parse_contact_phones(&phones, &[]).is_err());
    assert_eq!(
        parse_contact_phones_with_limit(&phones, 12, &[])
            .unwrap()
            .len(),
        12
    );
    assert_eq!(
        parse_contact_phones_with_limit(&phones[..11], 12, &[])
            .unwrap()
            .len(),
        11
    );
    let mut added = phones;
    added.push("+12025550143".into());
    assert!(parse_contact_phones_with_limit(&added, 12, &[]).is_err());
}

#[test]
fn numbers_outside_their_country_ranges_are_refused_unless_already_saved() {
    let typed = ["+1 202 555 0143".to_owned(), "+1 211 555 0143".to_owned()];
    let error = parse_contact_phones(&typed, &[]).unwrap_err();
    assert!(
        matches!(&error, CrmError::InvalidRequest(message)
            if message == "Phone number 2 is not a valid number for its country code."),
        "{error}"
    );
    let kept = parse_contact_phones(&typed, &["+12115550143".to_owned()]).unwrap();
    let kept: Vec<&str> = kept.iter().map(PhoneNumber::as_str).collect();
    assert_eq!(kept, ["+12025550143", "+12115550143"]);
}
