use proptest::prelude::*;

use super::*;

#[test]
fn rels_preserves_original_xml_verbatim_when_unmodified() {
    let raw = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <!-- untouched comment -->
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="doc/main.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/a?x=1&amp;y=2" TargetMode="External"/>
</Relationships>"#;

    let rels = Relationships::parse(RelSource::Package, raw).expect("parse rels");
    assert!(!rels.is_dirty());
    assert_eq!(rels.to_bytes(), raw);
    assert_eq!(rels.len(), 2);

    let r1 = RelId::parse("rId1").expect("valid");
    assert_eq!(
        rels.target_part(&r1)
            .expect("resolves")
            .as_ref()
            .map(PartPath::as_str),
        Some("/doc/main.xml")
    );
    let r2 = RelId::parse("rId2").expect("valid");
    assert_eq!(rels.target_part(&r2).expect("external is None"), None);
    assert_eq!(
        rels.get(&r2).map(|r| r.target.as_str()),
        Some("https://example.com/a?x=1&y=2")
    );
}

#[test]
fn rels_mutation_random_ids_and_duplicate_rejection() {
    let source = RelSource::Part(PartPath::parse("/doc/sections/sec1.xml").expect("valid"));
    let mut rels = Relationships::empty(source);
    let ids = IdSource::new(77);

    let target = PartPath::parse("/doc/media/img1.png").expect("valid");
    let rel_type = RelType::parse("http://example.com/rels/media").expect("valid");
    let id1 = rels.add_internal(rel_type.clone(), &target, Some(&ids));
    assert!(rels.is_dirty());
    assert_eq!(
        rels.target_part(&id1).expect("resolves").as_ref(),
        Some(&target)
    );
    assert_eq!(
        rels.get(&id1).map(|r| r.target.as_str()),
        Some("../media/img1.png")
    );

    let dup = Relationship {
        id: id1.clone(),
        rel_type,
        target: RelationshipTarget::External("https://example.com".into()),
    };
    assert!(matches!(rels.insert(dup), Err(OpcError::DuplicateRelId(_))));

    let bytes = rels.to_bytes();
    let reparsed = Relationships::parse(rels.source().clone(), &bytes).expect("reparse");
    assert_eq!(reparsed.len(), 1);
    assert_eq!(
        reparsed.target_part(&id1).expect("resolves").as_ref(),
        Some(&target)
    );
}

#[test]
fn rels_rejects_truncated_xml_and_unknown_target_mode() {
    let truncated = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="doc/main.xml"/>"#;
    assert!(matches!(
        Relationships::parse(RelSource::Package, truncated),
        Err(OpcError::Xml { .. })
    ));

    let bad_mode = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="doc/main.xml" TargetMode="Bogus"/>
</Relationships>"#;
    assert!(matches!(
        Relationships::parse(RelSource::Package, bad_mode),
        Err(OpcError::Xml { .. })
    ));
}

proptest! {
    #[test]
    fn prop_rels_roundtrip(
        targets in prop::collection::vec("[a-z0-9_]{1,10}", 0..6),
        external_urls in prop::collection::vec("[a-z0-9]{1,10}", 0..4),
    ) {
        let source = RelSource::Part(PartPath::parse("/doc/sub/page.xml").expect("valid"));
        let mut rels = Relationships::empty(source.clone());
        let rel_type = RelType::parse("http://example.com/rels/item").expect("valid");

        for name in &targets {
            let p = PartPath::parse(&format!("/doc/assets/{name}.xml")).expect("valid");
            rels.add_internal(rel_type.clone(), &p, None);
        }
        for slug in &external_urls {
            rels.add_external(rel_type.clone(), format!("https://example.com/{slug}?a=1&b=2"), None);
        }

        let bytes = rels.to_bytes();
        let reparsed = Relationships::parse(source, &bytes).expect("reparse");
        prop_assert!(!reparsed.is_dirty());
        prop_assert_eq!(reparsed.len(), rels.len());
        for (a, b) in rels.iter().zip(reparsed.iter()) {
            prop_assert_eq!(a, b);
        }
    }
}
