//! Jev domain: question and probability value objects, the provider port, and
//! the metered classification use case. No transport or infrastructure lives here.

#[cfg(feature = "batches")]
pub mod batches;
#[cfg(feature = "decisions")]
pub mod decisions;
pub mod models;
pub mod ports;
pub mod service;

#[cfg(all(feature = "batches", feature = "decisions"))]
pub mod batch_decisions;

pub use models::{
    BatchDecisionRequest, BatchDecisionResponse, DecisionRequest, DecisionResponse,
    DecisionValidationError, Evaluation, JevError, MAX_BATCH_QUESTIONS, MAX_BATCH_REQUEST_BYTES,
    MAX_DECISION_KEY_BYTES, MAX_DECISION_REQUEST_BYTES, MAX_QUESTION_CHARS, MAX_QUESTIONS,
    Probability, QuestionError, YesNoQuestion,
};
pub use ports::{JevProvider, YesNoClassifier};
pub use service::JevClassifier;
