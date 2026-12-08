use super::*;

#[test]
fn zero_is_not_an_imap_uid_epoch_or_next_uid() {
    assert_eq!(Uid::new(0), None);
    assert_eq!(UidValidity::new(0), None);
    assert_eq!(UidNext::new(0), None);
    assert_eq!(Uid::try_from(0_i64), Err(OutOfRange("UID")));
    assert_eq!(
        Uid::try_from(i64::from(u32::MAX) + 1),
        Err(OutOfRange("UID"))
    );
    assert_eq!(Uid::try_from(-1_i64), Err(OutOfRange("UID")));
    assert_eq!(Uid::try_from(7_i64).map(Uid::get), Ok(7));
    assert!(serde_json::from_str::<Uid>("0").is_err());
    assert_eq!(serde_json::to_string(&Uid::new(9).unwrap()).unwrap(), "9");
}

#[test]
fn uid_next_bounds_the_uids_already_assigned() {
    let next = UidNext::new(5).unwrap();
    assert_eq!(next.last_assigned(), Uid::new(4));
    assert!(next.covers(Uid::new(4).unwrap()));
    assert!(!next.covers(Uid::new(5).unwrap()));
    assert_eq!(UidNext::MIN.last_assigned(), None);
    assert_eq!(Uid::MAX.next(), None);
    assert_eq!(Uid::MIN.previous(), None);
}

#[test]
fn a_mod_sequence_is_nonzero_and_fits_63_bits() {
    assert_eq!(ModSeq::new(0), None);
    assert_eq!(ModSeq::new(ModSeq::MAX_VALUE + 1), None);
    let largest = ModSeq::new(ModSeq::MAX_VALUE).unwrap();
    assert_eq!(i64::from(largest), i64::MAX);
    assert!(serde_json::from_str::<ModSeq>("0").is_err());
    assert_eq!(
        serde_json::from_str::<ModSeq>("42").unwrap(),
        ModSeq::new(42).unwrap()
    );
}

#[test]
fn a_part_path_is_one_based_and_bounded() {
    use std::str::FromStr;
    assert_eq!(PartPath::from_str("0"), Ok(PartPath::Whole));
    let nested = PartPath::from_str("1.2.10").unwrap();
    assert_eq!(nested.to_string(), "1.2.10");
    for invalid in ["", "1.", ".1", "1.0", "a", "1..2", "-1", "70000"] {
        assert!(PartPath::from_str(invalid).is_err(), "{invalid}");
    }
    let deepest = vec!["1"; MAX_PART_DEPTH].join(".");
    assert!(PartPath::from_str(&deepest).is_ok());
    assert!(PartPath::from_str(&format!("{deepest}.1")).is_err());
}

#[test]
fn folder_and_message_ids_are_nonempty_bounded_and_printable() {
    assert!(FolderId::new("").is_err());
    assert!(MessageId::new("").is_err());
    assert!(FolderId::new("in\nbox").is_err());
    assert!(MessageId::new("m:\u{0}").is_err());
    assert!(FolderId::new("f".repeat(MAX_FOLDER_ID_BYTES + 1)).is_err());
    assert!(MessageId::new("m".repeat(MAX_MESSAGE_ID_BYTES + 1)).is_err());
    assert_eq!(
        MessageId::new("m".repeat(MAX_MESSAGE_ID_BYTES)).map(|id| id.as_str().len()),
        Ok(MAX_MESSAGE_ID_BYTES)
    );
    assert!(serde_json::from_str::<MessageId>("\"\"").is_err());
    assert_eq!(
        serde_json::to_string(&MessageId::from("g:a1")).unwrap(),
        "\"g:a1\""
    );
}
