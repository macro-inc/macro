#![deny(missing_docs)]
//! Yes/no classification of arbitrary JSON input with TypeSafe's Jev model.
//!
//! Hexagonal layout: [`domain`] owns the question and probability value
//! objects, the provider port, and the metered classification use case;
//! [`outbound`] implements the port against the TypeSafe API.
//!
//! The `decisions` feature adds the general named-decision use case: validated
//! [`domain::DecisionRequest`] inputs, trusted-user AI admission, bounded
//! concurrency and deadlines, and the existing classifier's usage recording.
//! Request/response types and request validation remain available without it.
//!
//! Jev domain: question and probability value objects, the provider port, and
//! the metered classification use case. No transport or infrastructure lives here.

#[cfg(all(feature = "batches", feature = "decisions"))]
pub mod batch_decisions;
#[cfg(feature = "batches")]
pub mod batches;
#[cfg(feature = "decisions")]
pub mod decisions;
pub mod models;
pub mod ports;
pub mod service;

pub use models::{
    BatchDecisionRequest, BatchDecisionResponse, DecisionRequest, DecisionResponse,
    DecisionValidationError, Evaluation, JevError, MAX_BATCH_QUESTIONS, MAX_BATCH_REQUEST_BYTES,
    MAX_DECISION_KEY_BYTES, MAX_DECISION_REQUEST_BYTES, MAX_QUESTION_CHARS, MAX_QUESTIONS,
    Probability, QuestionError, YesNoQuestion,
};
pub use ports::{JevProvider, YesNoClassifier};
pub use service::JevClassifier;
