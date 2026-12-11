use proptest::prelude::*;

use super::*;

#[test]
fn content_types_preserves_original_xml_verbatim_when_unmodified() {
    let raw = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <!-- keep this comment verbatim when untouched -->
  <Default Extension="RELS" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/doc/main%20part.xml" ContentType="application/vnd.example.main+xml"/>
</Types>"#;

    let ct = ContentTypes::parse(raw).expect("parse valid content types");
    assert!(!ct.is_dirty());
    assert_eq!(ct.to_bytes(), raw);

    let main_part = PartPath::parse("/DOC/Main Part.xml").expect("valid");
    assert_eq!(
        ct.lookup(&main_part).map(ContentType::as_str),
        Some("application/vnd.example.main+xml")
    );
    let rels_part = PartPath::package_rels();
    assert_eq!(
        ct.lookup(&rels_part).map(ContentType::as_str),
        Some(ContentType::RELATIONSHIPS)
    );
}

#[test]
fn content_types_dirty_tracking_and_mutations() {
    let mut ct = ContentTypes::with_opc_defaults();
    let part = PartPath::parse("/doc/body.xml").expect("valid");
    let custom = ContentType::parse("application/vnd.example.body+xml").expect("valid");
    ct.set_override(part.clone(), custom.clone());
    assert_eq!(ct.lookup(&part), Some(&custom));

    let serialized = ct.to_bytes();
    let mut reparsed = ContentTypes::parse(&serialized).expect("reparse");
    assert!(!reparsed.is_dirty());

    // Setting the exact same override again must not dirty the table.
    reparsed.set_override(part.clone(), custom);
    assert!(!reparsed.is_dirty());

    // Removing the override marks dirty and falls back to default xml.
    assert!(reparsed.remove_override(&part));
    assert!(reparsed.is_dirty());
    assert_eq!(
        reparsed.lookup(&part).map(ContentType::as_str),
        Some(ContentType::XML)
    );

    // Empty or invalid extension is rejected.
    assert!(reparsed.ensure_default("", ContentType::xml()).is_err());
    assert!(reparsed.set_default("bad.ext", ContentType::xml()).is_err());
}

#[test]
fn content_types_rejects_truncated_xml_and_deduplicates_on_set() {
    let truncated = br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="xml" ContentType="application/xml"/>"#;
    assert!(matches!(
        ContentTypes::parse(truncated),
        Err(OpcError::Xml { .. })
    ));

    let duplicated = br#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="xml" ContentType="text/xml"/>
  <Override PartName="/doc/a.xml" ContentType="application/vnd.example.v1+xml"/>
  <Override PartName="/doc/a.xml" ContentType="application/vnd.example.v2+xml"/>
</Types>"#;
    let mut ct = ContentTypes::parse(duplicated).expect("parse duplicated");
    let part = PartPath::parse("/doc/a.xml").expect("valid");
    let v2 = ContentType::parse("application/vnd.example.v2+xml").expect("valid");
    ct.set_override(part.clone(), v2.clone());
    assert!(ct.is_dirty());
    assert_eq!(ct.lookup(&part), Some(&v2));
    assert_eq!(ct.overrides().count(), 1);

    let text_xml = ContentType::parse("text/xml").expect("valid");
    ct.set_default("xml", text_xml.clone())
        .expect("set default");
    assert_eq!(ct.default_for("xml"), Some(&text_xml));
    assert_eq!(ct.defaults().count(), 1);
}

proptest! {
    #[test]
    fn prop_content_types_roundtrip(
        exts in prop::collection::vec(("[a-z]{2,6}", "[a-z]{3,8}", "[a-z0-9.+\\-]{3,12}"), 1..5),
        overrides in prop::collection::vec(("[a-z0-9_]{2,10}", "[a-z]{3,8}", "[a-z0-9.+\\-]{3,12}"), 0..5),
    ) {
        let mut ct = ContentTypes::new_empty();
        for (ext, ty, sub) in &exts {
            ct.set_default(ext, ContentType::parse(&format!("{ty}/{sub}")).expect("valid"))
                .expect("valid generated ext");
        }
        for (name, ty, sub) in &overrides {
            let path = PartPath::parse(&format!("/parts/{name}.xml")).expect("valid");
            ct.set_override(path, ContentType::parse(&format!("{ty}/{sub}")).expect("valid"));
        }

        let bytes = ct.to_bytes();
        let reparsed = ContentTypes::parse(&bytes).expect("reparse generated XML");
        prop_assert!(!reparsed.is_dirty());
        for (part, expected) in ct.overrides() {
            prop_assert_eq!(reparsed.lookup(part), Some(expected));
        }
        for (ext, expected) in ct.defaults() {
            prop_assert_eq!(reparsed.default_for(ext), Some(expected));
        }
    }
}
