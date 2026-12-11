use loro::{LoroDoc, LoroValue, ValueOrContainer};
use opc_core::{
    AssetStore, ContentType, EditSummary, OfficeEngine, OpcError, OpcPackage, PartPath, RelSource,
    RelType, Relationships,
};

use super::*;

#[derive(Clone, Debug)]
enum TestOp {
    NoOp,
    DeletePart(PartPath),
}

struct TestEngine;

impl OfficeEngine for TestEngine {
    type EditOp = TestOp;
    type Projection = Vec<u8>;
    type Error = OpcError;

    fn format_id(&self) -> &'static str {
        "test-suite-engine"
    }

    fn import(
        &self,
        package_bytes: &[u8],
        _assets: &mut dyn AssetStore,
    ) -> Result<LoroDoc, Self::Error> {
        let doc = LoroDoc::new();
        doc.get_map("root")
            .insert("pkg", package_bytes.to_vec())
            .expect("insert pkg");
        doc.commit();
        Ok(doc)
    }

    fn export(&self, doc: &LoroDoc, _assets: &dyn AssetStore) -> Result<Vec<u8>, Self::Error> {
        let Some(ValueOrContainer::Value(LoroValue::Binary(bytes))) =
            doc.get_map("root").get("pkg")
        else {
            return Err(OpcError::MissingPart("pkg".into()));
        };
        Ok(bytes.to_vec())
    }

    fn apply_edit(
        &self,
        doc: &LoroDoc,
        op: &Self::EditOp,
        assets: &mut dyn AssetStore,
    ) -> Result<EditSummary, Self::Error> {
        match op {
            TestOp::NoOp => Ok(EditSummary {
                touched_parts: Vec::new(),
                version: "0".into(),
            }),
            TestOp::DeletePart(path) => {
                let bytes = self.export(doc, assets)?;
                let mut pkg = OpcPackage::open(&bytes)?;
                pkg.delete_part(path);
                let updated = pkg.save()?;
                doc.get_map("root")
                    .insert("pkg", updated)
                    .expect("update pkg");
                doc.commit();
                Ok(EditSummary {
                    touched_parts: vec![path.clone()],
                    version: "1".into(),
                })
            }
        }
    }

    fn project(&self, doc: &LoroDoc) -> Result<Self::Projection, Self::Error> {
        self.export(doc, &FakeAssetStore::new())
    }
}

fn build_package_with_extra_part() -> (Vec<u8>, PartPath) {
    let mut pkg = OpcPackage::new();
    let main_path = PartPath::parse("/doc/main.xml").expect("valid");
    let extra_path = PartPath::parse("/doc/extra.xml").expect("valid");
    pkg.write_part(
        main_path.clone(),
        b"<doc/>".to_vec(),
        Some(ContentType::xml()),
    )
    .expect("write main");
    pkg.write_part(
        extra_path.clone(),
        b"<extra/>".to_vec(),
        Some(ContentType::xml()),
    )
    .expect("write extra");
    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &main_path, None);
    pkg.set_rels(&pkg_rels);
    (pkg.save().expect("save"), extra_path)
}

#[test]
fn verify_surgical_edit_rejects_silent_noop_and_counts_deletions_accurately() {
    let (bytes, extra_path) = build_package_with_extra_part();

    // Silent no-op when dirty parts are expected must fail with SurgicalEditNoOp.
    assert!(matches!(
        verify_surgical_edit(
            &TestEngine,
            &bytes,
            &TestOp::NoOp,
            std::slice::from_ref(&extra_path)
        ),
        Err(ConformanceError::SurgicalEditNoOp { .. })
    ));

    // Deleting /doc/extra.xml removes 1 part from the 4-part package (leaving 3 untouched parts:
    // /[Content_Types].xml, /_rels/.rels, /doc/main.xml).
    let report = verify_surgical_edit(
        &TestEngine,
        &bytes,
        &TestOp::DeletePart(extra_path.clone()),
        &[extra_path.clone(), PartPath::content_types()],
    )
    .expect("deletion surgical edit");
    assert_eq!(report.changed_parts, vec![extra_path]);
    assert_eq!(report.untouched_identical_parts, 3);
}
