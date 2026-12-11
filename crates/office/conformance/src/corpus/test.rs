use loro::LoroDoc;
use opc_core::{
    AssetStore, ContentType, EditSummary, OfficeEngine, OpcError, OpcPackage, PartPath,
};

use super::*;

struct IdentityEngine;

impl OfficeEngine for IdentityEngine {
    type EditOp = ();
    type Projection = ();
    type Error = OpcError;

    fn format_id(&self) -> &'static str {
        "identity"
    }

    fn import(
        &self,
        package_bytes: &[u8],
        _assets: &mut dyn AssetStore,
    ) -> Result<LoroDoc, Self::Error> {
        let _ = OpcPackage::open(package_bytes)?;
        let doc = LoroDoc::new();
        doc.get_map("root")
            .insert("raw", package_bytes.to_vec())
            .expect("insert raw");
        doc.commit();
        Ok(doc)
    }

    fn export(&self, doc: &LoroDoc, _assets: &dyn AssetStore) -> Result<Vec<u8>, Self::Error> {
        let Some(loro::ValueOrContainer::Value(loro::LoroValue::Binary(bytes))) =
            doc.get_map("root").get("raw")
        else {
            return Err(OpcError::MissingPart("raw".into()));
        };
        Ok(bytes.to_vec())
    }

    fn apply_edit(
        &self,
        _doc: &LoroDoc,
        _op: &Self::EditOp,
        _assets: &mut dyn AssetStore,
    ) -> Result<EditSummary, Self::Error> {
        Ok(EditSummary {
            touched_parts: Vec::new(),
            version: "0".into(),
        })
    }

    fn project(&self, _doc: &LoroDoc) -> Result<Self::Projection, Self::Error> {
        Ok(())
    }
}

struct RecordingHook {
    seen: Vec<String>,
}

impl ScorecardHook for RecordingHook {
    fn record(&mut self, result: &CorpusEntryResult) {
        self.seen.push(result.id.clone());
    }
}

struct PerfectVisualHook;

impl VisualDiffHook for PerfectVisualHook {
    fn compare(
        &self,
        _entry_id: &str,
        _before_bytes: &[u8],
        _after_bytes: &[u8],
    ) -> Result<VisualDiffScore, String> {
        Ok(VisualDiffScore {
            ssim: 1.0,
            max_pixel_delta: 0,
            notes: Some("identical".into()),
        })
    }
}

#[test]
fn corpus_runner_scores_valid_and_invalid_entries_and_calls_hooks() {
    let mut pkg = OpcPackage::new();
    pkg.write_part(
        PartPath::parse("/doc/main.xml").expect("valid"),
        b"<doc/>".to_vec(),
        Some(ContentType::xml()),
    )
    .expect("write");
    let valid_bytes = pkg.save().expect("save");

    let entries = vec![
        CorpusEntry {
            id: "good.opc".into(),
            bytes: valid_bytes,
        },
        CorpusEntry {
            id: "bad.opc".into(),
            bytes: b"not-a-zip".to_vec(),
        },
    ];

    let mut scorecard = RecordingHook { seen: Vec::new() };
    let visual = PerfectVisualHook;
    let report = run_corpus(
        &IdentityEngine,
        &entries,
        Some(&visual),
        Some(&mut scorecard),
    );

    assert_eq!(report.format_id, "identity");
    assert_eq!(report.total, 2);
    assert_eq!(report.passed, 1);
    assert_eq!(report.failed, 1);
    assert!(!report.all_passed());
    assert_eq!(scorecard.seen, vec!["good.opc", "bad.opc"]);
    assert!(report.entries[0].passed);
    assert_eq!(
        report.entries[0].visual_score.as_ref().map(|s| s.ssim),
        Some(1.0)
    );
    assert!(!report.entries[1].passed);
    assert!(report.entries[1].error.is_some());
}
