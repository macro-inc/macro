use opc_core::{ContentType, OpcPackage, PartPath, RelSource, RelType, Relationships};

use super::*;

fn sample_package() -> OpcPackage {
    let mut pkg = OpcPackage::new();
    let main_path = PartPath::parse("/doc/main.xml").expect("valid");
    pkg.write_part(
        main_path.clone(),
        b"<doc>hello</doc>".to_vec(),
        Some(ContentType::xml()),
    )
    .expect("write main");
    let mut rels = Relationships::empty(RelSource::Package);
    rels.add_internal(RelType::office_document(), &main_path, None);
    pkg.set_rels(&rels);
    pkg
}

#[test]
fn assert_byte_identical_parts_allows_only_expected_dirty_paths() {
    let before_bytes = sample_package().save().expect("save");
    let before = check_package_invariants(&before_bytes, "before").expect("valid");

    let mut modified = before.clone();
    let main_path = PartPath::parse("/doc/main.xml").expect("valid");
    modified
        .write_part(main_path.clone(), b"<doc>edited</doc>".to_vec(), None)
        .expect("write");
    let after_bytes = modified.save().expect("save after");
    let after = check_package_invariants(&after_bytes, "after").expect("valid");

    // Empty allowed list catches the modified part.
    let diffs = assert_byte_identical_parts(&before, &after, &[]).expect_err("must report diff");
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].path(), &main_path);

    // Allowing the modified part (even with different case) succeeds.
    let upper_main = PartPath::parse("/DOC/MAIN.XML").expect("valid");
    assert_byte_identical_parts(&before, &after, &[upper_main]).expect("allowed dirty");
}
