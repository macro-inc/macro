use proptest::prelude::*;

use super::*;

#[test]
fn part_path_normalizes_and_validates() {
    let p1 = PartPath::parse("doc/main.xml").expect("valid relative-like part path");
    let p2 = PartPath::parse("/doc/main.xml").expect("valid leading-slash part path");
    assert_eq!(p1, p2);
    assert_eq!(p1.as_str(), "/doc/main.xml");
    assert_eq!(p1.zip_entry_name(), "doc/main.xml");
    assert_eq!(p1.dir(), "/doc");
    assert_eq!(p1.file_name(), "main.xml");
    assert_eq!(p1.extension(), Some("xml"));
    assert_eq!(p1.opc_key(), "/doc/main.xml");
    assert_eq!(p1.rels_part_path().as_str(), "/doc/_rels/main.xml.rels");
    assert!(p1.rels_part_path().is_rels_part());
    assert_eq!(p1.rels_part_path().rels_source(), Some(RelSource::Part(p1)));

    let upper = PartPath::parse("/DOC/Main.XML").expect("valid mixed case");
    assert!(upper.eq_opc(&p2));
    assert_eq!(upper.opc_key(), p2.opc_key());

    let root_file = PartPath::content_types();
    assert_eq!(root_file.dir(), "");
    assert_eq!(root_file.file_name(), "[Content_Types].xml");
    assert!(root_file.is_content_types());

    let pkg_rels = PartPath::package_rels();
    assert!(pkg_rels.is_rels_part());
    assert_eq!(pkg_rels.extension(), Some("rels"));
    assert_eq!(pkg_rels.rels_source(), Some(RelSource::Package));
}

#[test]
fn part_path_rejects_invalid_and_traversal_inputs() {
    for bad in [
        "",
        "/",
        "//a.xml",
        "/a//b.xml",
        "/a/",
        "../secret.xml",
        "/a/../b.xml",
        "/a/./b.xml",
        r"a\b.xml",
        "/a/b?query=1",
        "/a/b#frag",
        "/a/b\0c.xml",
        "/a/b\nc.xml",
        "/a/b\x7fc.xml",
    ] {
        assert!(
            PartPath::parse(bad).is_err(),
            "expected PartPath::parse({bad:?}) to fail"
        );
    }
}

#[test]
fn rel_source_resolution_and_relative_targets() {
    let source = RelSource::Part(PartPath::parse("/pkg/items/item1.xml").expect("valid"));
    let resolved = source
        .resolve_target("../layouts/layout%201.xml#anchor")
        .expect("resolves relative with percent decoding and fragment");
    assert_eq!(resolved.as_str(), "/pkg/layouts/layout 1.xml");

    let rel_str = source.relative_target(&resolved);
    assert_eq!(rel_str, "../layouts/layout 1.xml");

    // Traversal above root must fail.
    assert!(source.resolve_target("../../../escape.xml").is_err());
    // Encoded backslash traversal must fail.
    assert!(source.resolve_target("..%5Cescape.xml").is_err());
    // Encoded dot-dot escaping root must fail.
    assert!(source.resolve_target("%2e%2e/%2e%2e/%2e%2e/x.xml").is_err());

    let pkg = RelSource::Package;
    let main = pkg
        .resolve_target("doc/main.xml")
        .expect("package relative target");
    assert_eq!(main.as_str(), "/doc/main.xml");
    assert_eq!(pkg.relative_target(&main), "doc/main.xml");

    // When target path equals the source's base_dir, relative_target must not return "".
    let nested_source = RelSource::Part(PartPath::parse("/a/b/c.xml").expect("valid"));
    let dir_named_target = PartPath::parse("/a/b").expect("valid");
    let rel_to_dir = nested_source.relative_target(&dir_named_target);
    assert_eq!(rel_to_dir, "../b");
    assert_eq!(
        nested_source.resolve_target(&rel_to_dir).expect("resolves"),
        dir_named_target
    );
}

#[test]
fn rel_id_and_id_source_behave_deterministically() {
    assert!(RelId::parse("rId1").is_ok());
    assert!(RelId::parse("_rel-2.a").is_ok());
    for bad in ["", "1abc", "-abc", "a:b", "rId 1", "rId<1>", "rId\n"] {
        assert!(
            RelId::parse(bad).is_err(),
            "expected RelId({bad:?}) to fail"
        );
    }

    let peer_a = IdSource::new(42);
    let peer_a_clone = IdSource::new(42);
    let peer_b = IdSource::new(43);
    assert_eq!(peer_a.next_rel_id(), peer_a_clone.next_rel_id());
    assert_ne!(peer_a.next_rel_id(), peer_b.next_rel_id());
}

#[test]
fn rel_type_and_content_type_validate() {
    assert!(RelType::parse(RelType::OFFICE_DOCUMENT).is_ok());
    assert!(RelType::parse(RelType::OFFICE_DOCUMENT_STRICT).is_ok());
    assert!(RelType::parse("urn:example:rel").is_ok());
    for bad in [
        "",
        "not-a-uri",
        "http://bad uri",
        "http://bad<uri>",
        "1bad:x",
    ] {
        assert!(
            RelType::parse(bad).is_err(),
            "expected RelType({bad:?}) to fail"
        );
    }

    let ct = ContentType::parse("application/xml; charset=utf-8").expect("valid with params");
    assert_eq!(ct.media_type(), "application/xml");
    assert!(ContentType::parse(ContentType::RELATIONSHIPS).is_ok());
    for bad in [
        "",
        "application",
        "application/",
        "/xml",
        "application/xml/extra",
        " application/xml",
        "application/xml\n",
        "application/xml; badparam",
    ] {
        assert!(
            ContentType::parse(bad).is_err(),
            "expected ContentType({bad:?}) to fail"
        );
    }
}

#[test]
fn blob_ref_sha256_and_xml_fragment_validate() {
    let blob = BlobRef::parse("sfs:abc_123-def.png").expect("valid blob ref");
    assert_eq!(blob.as_str(), "sfs:abc_123-def.png");
    assert_eq!(blob.scheme(), "sfs");
    assert_eq!(blob.id(), "abc_123-def.png");
    assert_eq!(BlobRef::from_id("abc_123-def.png").expect("valid"), blob);

    let digest = Sha256Hex::digest(b"hello opc");
    let doc_blob = BlobRef::from_document_sha256(&digest);
    assert_eq!(doc_blob.scheme(), "doc");
    assert_eq!(doc_blob.id(), digest.as_str());
    assert_eq!(
        BlobRef::parse(doc_blob.as_str()).expect("valid doc blob ref"),
        doc_blob
    );
    assert_eq!(
        BlobRef::from_document_id(digest.as_str()).expect("valid doc blob id"),
        doc_blob
    );

    for bad in [
        "",
        "sfs:",
        "doc:",
        "other:abc",
        "sfs:../etc/passwd",
        "doc:../etc/passwd",
        "sfs:a/b",
        "doc:a/b",
        "sfs:a b",
        "sfs:..",
        "sfs:.",
    ] {
        assert!(
            BlobRef::parse(bad).is_err(),
            "expected BlobRef({bad:?}) to fail"
        );
    }

    assert_eq!(digest.as_str().len(), 64);
    assert_eq!(Sha256Hex::parse(digest.as_str()).expect("valid"), digest);
    assert!(Sha256Hex::parse(&digest.as_str().to_ascii_uppercase()).is_err());
    assert!(Sha256Hex::parse("abc").is_err());

    let xml = XmlFragment::from_utf8(b"<root/>".to_vec()).expect("valid utf8");
    assert_eq!(xml.as_str(), "<root/>");
    assert_eq!(xml.as_bytes(), b"<root/>");
    assert_eq!(xml.sha256(), Sha256Hex::digest(b"<root/>"));
    assert!(XmlFragment::from_utf8(vec![0xff, 0xfe]).is_err());
}

proptest! {
    #[test]
    fn prop_valid_part_paths_roundtrip_and_canonicalize(
        segments in prop::collection::vec("[A-Za-z0-9_\\-]{1,12}", 1..5),
        leading_slash in any::<bool>(),
    ) {
        let joined = segments.join("/");
        let input = if leading_slash { format!("/{joined}") } else { joined.clone() };
        let parsed = PartPath::parse(&input).expect("generated segments are valid");
        prop_assert_eq!(parsed.as_str(), format!("/{joined}"));
        prop_assert_eq!(parsed.zip_entry_name(), joined.as_str());
        prop_assert_eq!(PartPath::parse(parsed.as_str()).expect("idempotent"), parsed.clone());

        let pkg = RelSource::Package;
        let rel = pkg.relative_target(&parsed);
        prop_assert_eq!(pkg.resolve_target(&rel).expect("resolves"), parsed);
    }

    #[test]
    fn prop_valid_rel_ids_roundtrip(
        first in "[A-Za-z_]",
        rest in "[A-Za-z0-9_\\-\\.]{0,20}",
    ) {
        let raw = format!("{first}{rest}");
        let id = RelId::parse(&raw).expect("valid NCName");
        prop_assert_eq!(id.as_str(), raw.as_str());
    }

    #[test]
    fn prop_valid_content_types_roundtrip(
        ty in "[a-z]{1,12}",
        sub in "[a-z0-9.+\\-]{1,24}",
    ) {
        let raw = format!("{ty}/{sub}");
        let ct = ContentType::parse(&raw).expect("valid mime");
        prop_assert_eq!(ct.as_str(), raw.as_str());
        prop_assert_eq!(ct.media_type(), raw.as_str());
    }

    #[test]
    fn prop_valid_blob_refs_roundtrip(id in "[A-Za-z0-9_\\-]{1,40}") {
        let raw = format!("sfs:{id}");
        let parsed = BlobRef::parse(&raw).expect("valid blob ref");
        prop_assert_eq!(parsed.as_str(), raw.as_str());
        prop_assert_eq!(parsed.id(), id.as_str());
    }

    #[test]
    fn prop_sha256_digest_always_parses(bytes in prop::collection::vec(any::<u8>(), 0..512)) {
        let digest = Sha256Hex::digest(&bytes);
        prop_assert_eq!(digest.as_str().len(), 64);
        prop_assert_eq!(Sha256Hex::parse(digest.as_str()).expect("valid digest"), digest);
    }
}
