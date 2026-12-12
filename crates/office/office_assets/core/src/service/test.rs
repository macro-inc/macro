use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures::executor::block_on;
use loro::LoroDoc;
use macro_user_id::user_id::MacroUserIdStr;
use opc_core::{
    AssetDescriptor, AssetStore, BlobRef, ContentType, OpcPackage, PartPath, RelSource, RelType,
    Relationships, Sha256Hex,
};

use super::{OfficeAssetOrchestrator, is_binary_part};
use crate::error::OfficeAssetError;
use crate::policy::AssetPolicy;
use crate::ports::AsyncAssetBlobStore;
use crate::staged::OPC_ASSETS_CONTAINER;

#[derive(Default)]
struct InMemoryAsyncBlobStore {
    blobs: Mutex<HashMap<BlobRef, Vec<u8>>>,
    uploaded_names: Mutex<Vec<String>>,
    requested_max_bytes: Mutex<Vec<usize>>,
    next_id: AtomicUsize,
    put_calls: AtomicUsize,
    get_calls: AtomicUsize,
}

impl InMemoryAsyncBlobStore {
    fn put_calls(&self) -> usize {
        self.put_calls.load(Ordering::SeqCst)
    }

    fn get_calls(&self) -> usize {
        self.get_calls.load(Ordering::SeqCst)
    }

    fn overwrite_raw(&self, blob_ref: &BlobRef, bytes: Vec<u8>) {
        self.blobs
            .lock()
            .expect("lock")
            .insert(blob_ref.clone(), bytes);
    }

    fn uploaded_names(&self) -> Vec<String> {
        self.uploaded_names.lock().expect("lock").clone()
    }

    fn requested_max_bytes(&self) -> Vec<usize> {
        self.requested_max_bytes.lock().expect("lock").clone()
    }
}

impl AsyncAssetBlobStore for InMemoryAsyncBlobStore {
    async fn put_blob(
        &self,
        _owner: &MacroUserIdStr<'_>,
        filename: &str,
        _content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> Result<BlobRef, OfficeAssetError> {
        self.put_calls.fetch_add(1, Ordering::SeqCst);
        self.uploaded_names
            .lock()
            .expect("lock")
            .push(filename.to_owned());
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let blob_ref =
            BlobRef::from_id(&format!("blob-{id}")).map_err(OfficeAssetError::InvalidBlobRef)?;
        self.blobs
            .lock()
            .expect("lock")
            .insert(blob_ref.clone(), bytes);
        Ok(blob_ref)
    }

    async fn get_blob(
        &self,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> Result<Vec<u8>, OfficeAssetError> {
        self.get_calls.fetch_add(1, Ordering::SeqCst);
        self.requested_max_bytes
            .lock()
            .expect("lock")
            .push(max_bytes);
        let blobs = self.blobs.lock().expect("lock");
        let Some(bytes) = blobs.get(blob_ref) else {
            return Err(OfficeAssetError::NotFound(blob_ref.clone()));
        };
        if bytes.len() > max_bytes {
            return Err(OfficeAssetError::TooLarge {
                byte_len: bytes.len() as u64,
                limit: max_bytes as u64,
            });
        }
        Ok(bytes.clone())
    }
}

fn test_owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("user@example.com").expect("valid user id")
}

fn build_package_with_duplicate_media() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let png = ContentType::parse("image/png").expect("valid");
    let svg = ContentType::parse("image/svg+xml").expect("valid");
    let bin = ContentType::parse("application/octet-stream").expect("valid");
    let xml = ContentType::xml();

    pkg.content_types_mut()
        .ensure_default("png", png.clone())
        .expect("default");
    pkg.content_types_mut()
        .ensure_default("svg", svg.clone())
        .expect("default");
    pkg.content_types_mut()
        .ensure_default("bin", bin.clone())
        .expect("default");

    let main_path = PartPath::parse("/word/document.xml").expect("valid");
    pkg.write_part(
        main_path.clone(),
        b"<w:document/>".to_vec(),
        Some(xml.clone()),
    )
    .expect("write");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &main_path, None);
    pkg.set_rels(&pkg_rels);

    let duplicate_png = b"\x89PNG\r\n\x1a\nsame-bytes".to_vec();
    pkg.write_part(
        PartPath::parse("/word/media/image1.png").expect("valid"),
        duplicate_png.clone(),
        None,
    )
    .expect("write");
    pkg.write_part(
        PartPath::parse("/word/media/image2.png").expect("valid"),
        duplicate_png,
        None,
    )
    .expect("write");
    // SVG inside /media/ must be offloaded even though its content type ends with +xml.
    pkg.write_part(
        PartPath::parse("/word/media/icon.svg").expect("valid"),
        b"<svg/>".to_vec(),
        None,
    )
    .expect("write");
    // Embedded OLE binary must be offloaded.
    pkg.write_part(
        PartPath::parse("/word/embeddings/object1.bin").expect("valid"),
        vec![0xDE, 0xAD, 0xBE, 0xEF],
        None,
    )
    .expect("write");
    // Non-UTF-8 .xml part must be offloaded.
    pkg.write_part(
        PartPath::parse("/word/customXml/raw.xml").expect("valid"),
        vec![0xFF, 0xFE, 0x00, 0x3C],
        Some(xml),
    )
    .expect("write");

    pkg.save().expect("save package")
}

#[test]
fn stage_package_binaries_deduplicates_before_upload_and_stages_all_binary_classes() {
    let store = InMemoryAsyncBlobStore::default();
    let orchestrator = OfficeAssetOrchestrator::new(&store);
    let owner = test_owner();
    let package_bytes = build_package_with_duplicate_media();

    let mut staged = block_on(orchestrator.stage_package_binaries(&owner, &package_bytes))
        .expect("stage package binaries");

    // 4 unique binaries: duplicate PNG (uploaded once), SVG in /media/, OLE .bin, non-UTF-8 .xml.
    assert_eq!(store.put_calls(), 4);
    assert_eq!(staged.len(), 4);
    for name in store.uploaded_names() {
        assert!(name.starts_with("office-asset-"));
        assert!(!name.contains('/'));
    }

    let png_ct = ContentType::parse("image/png").expect("valid");
    let png_bytes = b"\x89PNG\r\n\x1a\nsame-bytes";
    let d1 = staged.put_asset(png_bytes, &png_ct).expect("staged png");
    let d2 = staged.put_asset(png_bytes, &png_ct).expect("dedup png");
    assert_eq!(d1, d2);
    assert!(d1.blob_ref.as_str().starts_with("sfs:blob-"));
    assert_eq!(
        staged
            .get_asset(&d1.blob_ref, &d1.sha256)
            .expect("read staged"),
        png_bytes
    );

    let svg_ct = ContentType::parse("image/svg+xml").expect("valid");
    assert!(staged.put_asset(b"<svg/>", &svg_ct).is_ok());

    let bin_ct = ContentType::parse("application/octet-stream").expect("valid");
    assert!(staged.put_asset(&[0xDE, 0xAD, 0xBE, 0xEF], &bin_ct).is_ok());

    let xml_ct = ContentType::xml();
    assert!(staged.put_asset(&[0xFF, 0xFE, 0x00, 0x3C], &xml_ct).is_ok());
    // Inline UTF-8 XML part was NOT uploaded or staged.
    assert!(staged.put_asset(b"<w:document/>", &xml_ct).is_err());
}

#[test]
fn prefetch_for_export_deduplicates_and_verifies_length_and_hash() {
    let store = InMemoryAsyncBlobStore::default();
    let orchestrator = OfficeAssetOrchestrator::new(&store);
    let owner = test_owner();
    let png_ct = ContentType::parse("image/png").expect("valid");
    let bytes = b"\x89PNG\r\n\x1a\nverified".to_vec();

    let desc = block_on(orchestrator.upload_blob(&owner, bytes.clone(), &png_ct, Some("hero.png")))
        .expect("upload");

    let doc = LoroDoc::new();
    let map = doc.get_map(OPC_ASSETS_CONTAINER);
    let json = serde_json::to_string(&desc).expect("json");
    map.insert("/ppt/media/image1.png", json.as_str())
        .expect("insert");
    map.insert("/ppt/media/image2.png", json.as_str())
        .expect("insert");
    doc.commit();

    let staged = block_on(orchestrator.prefetch_for_export(&doc)).expect("prefetch");
    assert_eq!(store.get_calls(), 1, "duplicate BlobRef fetched only once");
    assert_eq!(
        store.requested_max_bytes(),
        vec![bytes.len()],
        "get_blob must bound reads to desc.byte_len, not policy.max_asset_bytes"
    );
    assert_eq!(
        staged.get_asset(&desc.blob_ref, &desc.sha256).expect("get"),
        bytes
    );

    // Tamper with stored bytes of same length -> HashMismatch.
    let mut tampered_same_len = bytes.clone();
    tampered_same_len[0] ^= 0xFF;
    store.overwrite_raw(&desc.blob_ref, tampered_same_len);
    assert!(matches!(
        block_on(orchestrator.prefetch_for_export(&doc)),
        Err(OfficeAssetError::HashMismatch { .. })
    ));

    // Tamper with shorter stored length -> LengthMismatch.
    store.overwrite_raw(&desc.blob_ref, b"short".to_vec());
    assert!(matches!(
        block_on(orchestrator.prefetch_for_export(&doc)),
        Err(OfficeAssetError::LengthMismatch { .. })
    ));

    // Tamper with longer stored payload (still <= policy.max_asset_bytes) ->
    // get_blob rejects at desc.byte_len and orchestrator maps TooLarge to LengthMismatch.
    let mut oversized_for_desc = bytes.clone();
    oversized_for_desc.extend_from_slice(b"-extra-trailing-bytes");
    store.overwrite_raw(&desc.blob_ref, oversized_for_desc);
    assert!(matches!(
        block_on(orchestrator.prefetch_for_export(&doc)),
        Err(OfficeAssetError::LengthMismatch {
            expected,
            actual,
            ..
        }) if expected == bytes.len() as u64 && actual > expected
    ));
}

#[test]
fn prefetch_rejects_conflicting_descriptors_and_over_budget_before_fetching() {
    let store = InMemoryAsyncBlobStore::default();
    let policy = AssetPolicy::new(10, 15, 2).expect("policy");
    let orchestrator = OfficeAssetOrchestrator::with_policy(&store, policy);
    let ct = ContentType::parse("image/png").expect("valid");
    let blob_ref = BlobRef::from_id("same").expect("valid");

    let d1 = AssetDescriptor {
        blob_ref: blob_ref.clone(),
        sha256: Sha256Hex::digest(b"aaaa"),
        content_type: ct.clone(),
        byte_len: 4,
    };
    let d2 = AssetDescriptor {
        blob_ref,
        sha256: Sha256Hex::digest(b"bbbb"),
        content_type: ct.clone(),
        byte_len: 4,
    };

    assert!(matches!(
        block_on(orchestrator.prefetch_descriptors(&[d1, d2])),
        Err(OfficeAssetError::CorruptAssetIndex(_))
    ));
    assert_eq!(store.get_calls(), 0);

    let oversize = AssetDescriptor {
        blob_ref: BlobRef::from_id("too-big").expect("valid"),
        sha256: Sha256Hex::digest(&[0_u8; 11]),
        content_type: ct.clone(),
        byte_len: 11,
    };
    assert!(matches!(
        block_on(orchestrator.prefetch_descriptors(&[oversize])),
        Err(OfficeAssetError::TooLarge {
            byte_len: 11,
            limit: 10
        })
    ));
    assert_eq!(store.get_calls(), 0);

    let b1 = AssetDescriptor {
        blob_ref: BlobRef::from_id("b1").expect("valid"),
        sha256: Sha256Hex::digest(&[1_u8; 8]),
        content_type: ct.clone(),
        byte_len: 8,
    };
    let b2 = AssetDescriptor {
        blob_ref: BlobRef::from_id("b2").expect("valid"),
        sha256: Sha256Hex::digest(&[2_u8; 8]),
        content_type: ct,
        byte_len: 8,
    };
    assert!(matches!(
        block_on(orchestrator.prefetch_descriptors(&[b1, b2])),
        Err(OfficeAssetError::BatchBudgetExceeded {
            total_bytes: 16,
            limit: 15
        })
    ));
    assert_eq!(store.get_calls(), 0);
}

#[test]
fn stage_blobs_enforces_budgets_before_uploading() {
    let store = InMemoryAsyncBlobStore::default();
    let policy = AssetPolicy::new(8, 12, 2).expect("policy");
    let orchestrator = OfficeAssetOrchestrator::with_policy(&store, policy);
    let owner = test_owner();
    let ct = ContentType::parse("image/png").expect("valid");

    let err = block_on(orchestrator.stage_blobs(
        &owner,
        vec![
            (None, ct.clone(), vec![1_u8; 7]),
            (None, ct.clone(), vec![2_u8; 7]),
        ],
    ))
    .expect_err("batch budget must fail before upload");
    assert!(matches!(
        err,
        OfficeAssetError::BatchBudgetExceeded {
            total_bytes: 14,
            limit: 12
        }
    ));
    assert_eq!(store.put_calls(), 0);

    // Duplicate items deduplicate below batch budget and upload only once.
    let staged = block_on(orchestrator.stage_blobs(
        &owner,
        vec![
            (Some("first.png".to_owned()), ct.clone(), vec![1_u8; 7]),
            (Some("second.png".to_owned()), ct, vec![1_u8; 7]),
        ],
    ))
    .expect("deduplicated batch fits");
    assert_eq!(store.put_calls(), 1);
    assert_eq!(staged.len(), 1);
}

#[test]
fn binary_part_classification_covers_media_fonts_embeddings_and_xml() {
    let xml_ct = ContentType::xml();
    let rels_ct = ContentType::relationships();
    let svg_ct = ContentType::parse("image/svg+xml").expect("valid");
    let font_ct =
        ContentType::parse("application/vnd.openxmlformats-officedocument.obfuscatedFont")
            .expect("valid");
    let bin_ct = ContentType::parse("application/octet-stream").expect("valid");

    assert!(!is_binary_part(
        &PartPath::parse("/ppt/slides/slide1.xml").unwrap(),
        &xml_ct,
        b"<p:sld/>"
    ));
    // Valid UTF-8 .rels inside a binary directory stay inline XML relationships.
    assert!(!is_binary_part(
        &PartPath::parse("/word/activeX/_rels/activeX1.xml.rels").unwrap(),
        &rels_ct,
        b"<Relationships/>"
    ));
    // Anchored prefixes: /ppt/activeX/*.xml matches slides_core (inline XML), while
    // /word/activeX/*.xml matches word_core (offloaded) and nested /word/custom/media/ stays inline.
    assert!(!is_binary_part(
        &PartPath::parse("/ppt/activeX/activeX1.xml").unwrap(),
        &xml_ct,
        b"<ax/>"
    ));
    assert!(!is_binary_part(
        &PartPath::parse("/word/custom/media/meta.xml").unwrap(),
        &xml_ct,
        b"<meta/>"
    ));
    assert!(is_binary_part(
        &PartPath::parse("/ppt/media/image1.svg").unwrap(),
        &svg_ct,
        b"<svg/>"
    ));
    assert!(is_binary_part(
        &PartPath::parse("/xl/media/chart.png").unwrap(),
        &ContentType::parse("image/png").unwrap(),
        b"png"
    ));
    assert!(is_binary_part(
        &PartPath::parse("/xl/printerSettings/printerSettings1.bin").unwrap(),
        &bin_ct,
        b"printer"
    ));
    assert!(is_binary_part(
        &PartPath::parse("/xl/vbaProject.bin").unwrap(),
        &bin_ct,
        b"vba"
    ));
    assert!(is_binary_part(
        &PartPath::parse("/word/fonts/font1.odttf").unwrap(),
        &font_ct,
        b"font"
    ));
    assert!(is_binary_part(
        &PartPath::parse("/word/activeX/activeX1.xml").unwrap(),
        &xml_ct,
        b"<ax/>"
    ));
    assert!(is_binary_part(
        &PartPath::parse("/word/custom.xml").unwrap(),
        &xml_ct,
        &[0xFF, 0xFE]
    ));
}
