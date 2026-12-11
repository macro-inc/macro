//! Standardized pure-Rust conformance and corpus testing harness for [`opc_core::OfficeEngine`]
//! implementations.
//!
//! Format engines (`.docx`, `.pptx`, `.xlsx`) depend on `office_conformance` as a
//! `dev-dependency` to verify:
//!
//! - Byte-exact no-op round-trip fidelity ([`verify_noop_roundtrip`]).
//! - Surgical edit isolation ([`verify_surgical_edit`]).
//! - Multi-peer Loro CRDT convergence across merge schedules ([`verify_crdt_convergence`],
//!   [`verify_multi_peer_convergence`]).
//! - Corpus batch scoring with pluggable visual-diff and scorecard hooks ([`run_corpus`]).

#![deny(missing_docs)]

pub mod corpus;
pub mod error;
pub mod fake_asset_store;
pub mod invariants;
pub mod scorecard;
pub mod suite;

pub use corpus::{CorpusEntry, CorpusEntryResult, CorpusReport, run_corpus};
pub use error::ConformanceError;
pub use fake_asset_store::FakeAssetStore;
pub use invariants::{
    PartDiff, assert_byte_identical_parts, check_package_invariants, diff_packages,
};
pub use scorecard::{NoopScorecardHook, ScorecardHook, VisualDiffHook, VisualDiffScore};
pub use suite::{
    ConvergenceReport, RoundtripReport, SurgicalEditReport, verify_crdt_convergence,
    verify_multi_peer_convergence, verify_noop_roundtrip, verify_noop_roundtrip_with_bytes,
    verify_surgical_edit,
};
