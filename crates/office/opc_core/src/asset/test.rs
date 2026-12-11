use std::collections::HashMap;

use super::*;

struct InMemoryStore {
    blobs: HashMap<BlobRef, Vec<u8>>,
}

impl InMemoryStore {
    fn new() -> Self {
        Self {
            blobs: HashMap::new(),
        }
    }
}

impl AssetStore for InMemoryStore {
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &ContentType,
    ) -> Result<AssetDescriptor, AssetError> {
        let sha256 = Sha256Hex::digest(bytes);
        let blob_ref = BlobRef::from_id(sha256.as_str()).expect("hex is valid blob id");
        self.blobs.insert(blob_ref.clone(), bytes.to_vec());
        Ok(AssetDescriptor {
            blob_ref,
            sha256,
            content_type: content_type.clone(),
            byte_len: bytes.len() as u64,
        })
    }

    fn get_asset(
        &self,
        blob_ref: &BlobRef,
        expected_sha256: &Sha256Hex,
    ) -> Result<Vec<u8>, AssetError> {
        let bytes = self
            .blobs
            .get(blob_ref)
            .ok_or_else(|| AssetError::NotFound(blob_ref.clone()))?;
        let actual = Sha256Hex::digest(bytes);
        if &actual != expected_sha256 {
            return Err(AssetError::HashMismatch {
                blob_ref: blob_ref.clone(),
                expected: expected_sha256.clone(),
                actual,
            });
        }
        Ok(bytes.clone())
    }
}

#[test]
fn extract_and_materialize_binary_part_verifies_integrity() {
    let mut pkg = OpcPackage::new();
    let img_path = PartPath::parse("/media/pic.png").expect("valid");
    let png_ct = ContentType::parse("image/png").expect("valid");
    pkg.content_types_mut()
        .ensure_default("png", png_ct.clone())
        .expect("valid ext");
    let payload = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 42];
    pkg.write_part(img_path.clone(), payload.clone(), None)
        .expect("write");

    let mut store = InMemoryStore::new();
    let desc = extract_binary_part(&pkg, &img_path, &mut store).expect("extract");
    assert_eq!(desc.content_type, png_ct);
    assert_eq!(desc.byte_len, payload.len() as u64);
    assert_eq!(desc.sha256, Sha256Hex::digest(&payload));

    let mut target_pkg = OpcPackage::new();
    target_pkg
        .content_types_mut()
        .ensure_default("png", png_ct)
        .expect("valid ext");
    materialize_binary_part(&mut target_pkg, img_path.clone(), &desc, &store).expect("materialize");
    assert_eq!(
        target_pkg.read_part(&img_path).expect("read").as_ref(),
        payload.as_slice()
    );

    // Corrupting blob causes HashMismatch on materialize.
    store
        .blobs
        .insert(desc.blob_ref.clone(), vec![0; payload.len()]);
    assert!(matches!(
        materialize_binary_part(&mut target_pkg, img_path, &desc, &store),
        Err(OpcError::Asset(AssetError::HashMismatch { .. }))
    ));
}
