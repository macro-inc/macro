use super::*;
use crate::zip_io::ZipWriter;

fn build_sample_package_bytes() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let main_path = PartPath::parse("/doc/main.xml").expect("valid");
    let main_ct = ContentType::parse("application/vnd.example.main+xml").expect("valid");
    pkg.write_part(
        main_path.clone(),
        b"<doc><p>Hello OPC</p></doc>".to_vec(),
        Some(main_ct),
    )
    .expect("write main");

    let img_path = PartPath::parse("/doc/media/logo.png").expect("valid");
    let img_ct = ContentType::parse("image/png").expect("valid");
    pkg.content_types_mut()
        .ensure_default("png", img_ct)
        .expect("valid ext");
    pkg.write_part(
        img_path.clone(),
        vec![0x89, b'P', b'N', b'G', 1, 2, 3],
        None,
    )
    .expect("write image");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &main_path, None);
    pkg.set_rels(&pkg_rels);

    let mut main_rels = Relationships::empty(RelSource::Part(main_path));
    main_rels.add_internal(
        RelType::parse("http://example.com/rels/image").expect("valid"),
        &img_path,
        None,
    );
    pkg.set_rels(&main_rels);

    pkg.save().expect("save package")
}

#[test]
fn open_save_noop_preserves_every_part_byte_for_byte() {
    let original_bytes = build_sample_package_bytes();
    let opened = OpcPackage::open(&original_bytes).expect("open");
    opened.validate_invariants().expect("invariants valid");
    assert_eq!(
        opened.main_document_part().expect("main part").as_str(),
        "/doc/main.xml"
    );

    let saved_bytes = opened.save().expect("save");
    let reopened = OpcPackage::open(&saved_bytes).expect("reopen");
    reopened.validate_invariants().expect("invariants valid");

    let paths_before: Vec<PartPath> = opened.part_paths().cloned().collect();
    let paths_after: Vec<PartPath> = reopened.part_paths().cloned().collect();
    assert_eq!(paths_before, paths_after);
    for path in &paths_before {
        assert_eq!(
            opened.read_part(path).expect("read before").as_ref(),
            reopened.read_part(path).expect("read after").as_ref(),
            "part {path} differed across noop round-trip"
        );
    }
}

#[test]
fn open_rejects_duplicate_case_insensitive_parts_and_traversal() {
    let ct = ContentTypes::with_opc_defaults().to_bytes();

    // Duplicate case-insensitive part name.
    let mut w = ZipWriter::new();
    w.add(
        "[Content_Types].xml",
        WriteData::Fresh {
            data: &ct,
            compress: false,
        },
    )
    .expect("add ct");
    w.add(
        "doc/Main.xml",
        WriteData::Fresh {
            data: b"<a/>",
            compress: false,
        },
    )
    .expect("add 1");
    w.add(
        "doc/main.xml",
        WriteData::Fresh {
            data: b"<b/>",
            compress: false,
        },
    )
    .expect("add 2");
    let dup_bytes = w.finish().expect("finish");
    assert!(matches!(
        OpcPackage::open(&dup_bytes),
        Err(OpcError::DuplicatePart(_))
    ));

    // Path traversal entry in ZIP.
    let mut w2 = ZipWriter::new();
    w2.add(
        "[Content_Types].xml",
        WriteData::Fresh {
            data: &ct,
            compress: false,
        },
    )
    .expect("add ct");
    w2.add(
        "../evil.xml",
        WriteData::Fresh {
            data: b"<x/>",
            compress: false,
        },
    )
    .expect("add evil");
    let evil_bytes = w2.finish().expect("finish");
    assert!(matches!(
        OpcPackage::open(&evil_bytes),
        Err(OpcError::Validation(_))
    ));
}

#[test]
fn validate_invariants_detects_missing_ct_dangling_override_dups_and_dangling_rels() {
    let mut pkg = OpcPackage::new();
    // 1. Part with no content type.
    pkg.write_part(
        PartPath::parse("/doc/raw.unknownext").expect("valid"),
        b"raw".to_vec(),
        None,
    )
    .expect("write");

    // 2. Dangling content-type override.
    pkg.content_types_mut().set_override(
        PartPath::parse("/doc/ghost.xml").expect("valid"),
        ContentType::xml(),
    );

    // 3. .rels with duplicate RelId and dangling internal target.
    let bad_rels_xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="doc/missing.xml"/>
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="doc/missing.xml"/>
</Relationships>"#;
    pkg.write_part(PartPath::package_rels(), bad_rels_xml.to_vec(), None)
        .expect("write bad rels");

    let violations = pkg.validate_invariants().expect_err("must fail invariants");
    assert!(
        violations
            .iter()
            .any(|v| matches!(v, OpcInvariantViolation::MissingPartContentType { .. }))
    );
    assert!(
        violations
            .iter()
            .any(|v| matches!(v, OpcInvariantViolation::DanglingContentTypeOverride { .. }))
    );
    assert!(
        violations
            .iter()
            .any(|v| matches!(v, OpcInvariantViolation::DuplicateRelId { .. }))
    );
    assert!(
        violations
            .iter()
            .any(|v| matches!(v, OpcInvariantViolation::DanglingRelTarget { .. }))
    );
}

#[test]
fn open_surfaces_content_types_zip_errors_and_part_entry_tracks_dirty_ct() {
    let original = build_sample_package_bytes();
    let mut opened = OpcPackage::open(&original).expect("open");
    let ct_path = PartPath::content_types();
    assert!(!opened.part_entry(&ct_path).expect("ct entry").is_modified);

    opened
        .content_types_mut()
        .ensure_default("txt", ContentType::parse("text/plain").expect("valid"))
        .expect("valid ext");
    let dirty_entry = opened.part_entry(&ct_path).expect("ct entry");
    assert!(dirty_entry.is_modified);
    assert_eq!(
        dirty_entry.uncompressed_size,
        opened.content_types().to_bytes().len() as u64
    );

    // Corrupting the payload bytes of [Content_Types].xml must surface OpcError::Zip, not MissingPart.
    let mut corrupted = original;
    let ct_name_pos = corrupted
        .windows(b"[Content_Types].xml".len())
        .position(|w| w == b"[Content_Types].xml")
        .expect("ct local header name");
    let data_pos = ct_name_pos + b"[Content_Types].xml".len();
    corrupted[data_pos] ^= 0xFF;
    assert!(matches!(
        OpcPackage::open(&corrupted),
        Err(OpcError::Zip(_))
    ));
}
