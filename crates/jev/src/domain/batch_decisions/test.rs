use super::*;
use crate::domain::{DecisionRequest, DecisionResponse};
use async_trait::async_trait;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::Mutex;

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|batches@example.com".to_owned()).unwrap()
}

/// Answers each question with its index over 1000, and fails any request
/// whose first key is in `failing`.
struct Indexed {
    failing: Vec<String>,
    sizes: Mutex<Vec<usize>>,
}

#[async_trait]
impl DecisionService for Indexed {
    async fn decide(
        &self,
        _: MacroUserIdStr<'static>,
        request: DecisionRequest,
    ) -> Result<DecisionResponse, DecisionError> {
        self.sizes.lock().unwrap().push(request.questions.len());
        if request
            .questions
            .keys()
            .any(|key| self.failing.contains(key))
        {
            return Err(DecisionError::Busy);
        }
        Ok(DecisionResponse {
            probabilities: request
                .questions
                .keys()
                .map(|key| (key.clone(), key.parse::<f32>().unwrap() / 1000.0))
                .collect(),
        })
    }
}

fn questions(count: usize) -> BTreeMap<String, String> {
    (0..count)
        .map(|index| {
            (
                format!("q{index:03}"),
                format!("Is element {index} the target?"),
            )
        })
        .collect()
}

#[tokio::test]
async fn seventy_questions_go_as_three_requests_and_keep_their_keys() {
    let service = Indexed {
        failing: vec![],
        sizes: Mutex::new(vec![]),
    };
    let response = decide_batch(
        &service,
        owner(),
        BatchDecisionRequest {
            input: json!({"page": "x"}),
            questions: questions(70),
        },
        BATCH_DEADLINE,
    )
    .await
    .unwrap();
    let mut sizes = service.sizes.lock().unwrap().clone();
    sizes.sort_unstable();
    assert_eq!(sizes, [6, 32, 32]);
    assert_eq!(response.probabilities.len(), 70);
    assert!(response.unanswered.is_empty());
    // decide_in_batches keys each request's questions by their position in the whole list.
    assert_eq!(response.probabilities["q000"], 0.0);
    assert_eq!(response.probabilities["q069"], 0.069);
}

#[tokio::test]
async fn a_failed_request_loses_only_its_own_questions() {
    let service = Indexed {
        failing: vec!["32".to_owned()],
        sizes: Mutex::new(vec![]),
    };
    let response = decide_batch(
        &service,
        owner(),
        BatchDecisionRequest {
            input: json!(null),
            questions: questions(40),
        },
        BATCH_DEADLINE,
    )
    .await
    .unwrap();
    assert_eq!(response.probabilities.len(), 32);
    assert_eq!(response.unanswered.len(), 8);
    assert_eq!(response.unanswered[0], "q032");
}

#[tokio::test]
async fn every_request_failing_fails_the_batch() {
    let service = Indexed {
        failing: vec!["0".to_owned()],
        sizes: Mutex::new(vec![]),
    };
    let error = decide_batch(
        &service,
        owner(),
        BatchDecisionRequest {
            input: json!(null),
            questions: questions(3),
        },
        BATCH_DEADLINE,
    )
    .await
    .unwrap_err();
    // Every request failed the same way: the batch says how, not just that it failed.
    assert_eq!(error, DecisionError::Busy);
}

#[tokio::test]
async fn too_many_questions_are_refused_before_any_request() {
    let service = Indexed {
        failing: vec![],
        sizes: Mutex::new(vec![]),
    };
    let error = decide_batch(
        &service,
        owner(),
        BatchDecisionRequest {
            input: json!(null),
            questions: questions(257),
        },
        BATCH_DEADLINE,
    )
    .await
    .unwrap_err();
    assert!(matches!(error, DecisionError::InvalidRequest(_)));
    assert!(service.sizes.lock().unwrap().is_empty());
}
