//! Named decisions over more than 32 questions: one admitted, metered
//! [`DecisionService::decide`] per 32 questions, all at once, under one
//! deadline ([`decide_in_batches`]). A request that fails or is late loses
//! only its own questions, which come back as `unanswered`.

use std::sync::Mutex;
use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;

use super::batches::{Answer, BatchedOutcome, decide_in_batches};
use super::decisions::{DecisionError, DecisionService};
use super::{BatchDecisionRequest, BatchDecisionResponse};

#[cfg(test)]
mod test;

/// The whole batch's deadline: System One answers 32 questions in well under
/// a second when healthy, and a browser step waits on this.
pub const BATCH_DEADLINE: Duration = Duration::from_secs(8);

/// Asks every question of `request` for `owner`, in requests of at most 32.
/// Fails only when the request is invalid or no request answered at all.
#[tracing::instrument(
    name = "jev.decide_batch",
    skip_all,
    fields(question_count = request.questions.len(), unanswered = tracing::field::Empty),
    err
)]
pub async fn decide_batch<Service: DecisionService + ?Sized>(
    service: &Service,
    owner: MacroUserIdStr<'static>,
    request: BatchDecisionRequest,
    deadline: Duration,
) -> Result<BatchDecisionResponse, DecisionError> {
    request.validate()?;
    let BatchDecisionRequest { input, questions } = request;
    let (names, questions): (Vec<String>, Vec<String>) = questions.into_iter().unzip();
    // The first request's error, so a batch every request of which failed says why (402, 503).
    let first_error: Mutex<Option<DecisionError>> = Mutex::new(None);
    let decision = decide_in_batches(&input, &questions, deadline, |batch| {
        let first_error = &first_error;
        let decided = service.decide(owner.clone(), batch);
        async move {
            decided.await.inspect_err(|error| {
                if let Ok(mut first) = first_error.lock() {
                    first.get_or_insert(*error);
                }
            })
        }
    })
    .await;
    match decision.outcome() {
        BatchedOutcome::Answered => {}
        BatchedOutcome::TimedOut => return Err(DecisionError::Timeout),
        BatchedOutcome::Failed => {
            let first = first_error.lock().ok().and_then(|first| *first);
            return Err(first.unwrap_or(DecisionError::Failed));
        }
    }
    let mut response = BatchDecisionResponse {
        probabilities: Default::default(),
        unanswered: Vec::new(),
    };
    for (name, answer) in names.into_iter().zip(decision.answers) {
        match answer {
            Answer::Probability(probability) => {
                response.probabilities.insert(name, probability);
            }
            Answer::Failed | Answer::TimedOut => response.unanswered.push(name),
        }
    }
    tracing::Span::current().record("unanswered", response.unanswered.len());
    Ok(response)
}
