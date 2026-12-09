//! Retain finish metadata until usage is recorded and the answer can be validated.
use rig_core::{
    completion::{CompletionError, CompletionModel, CompletionRequest, CompletionResponse},
    providers::{anthropic, gemini, openai},
    streaming::StreamingCompletionResponse,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) trait Finished {
    fn finished(&self) -> bool;
}

impl Finished for anthropic::completion::CompletionResponse {
    fn finished(&self) -> bool {
        self.stop_reason.as_deref() == Some("end_turn")
    }
}

impl Finished for openai::completion::CompletionResponse {
    fn finished(&self) -> bool {
        self.choices
            .first()
            .is_some_and(|choice| choice.finish_reason == "stop")
    }
}

impl Finished for openai::responses_api::CompletionResponse {
    fn finished(&self) -> bool {
        matches!(
            self.status,
            openai::responses_api::ResponseStatus::Completed
        ) && self.incomplete_details.is_none()
    }
}

impl Finished for gemini::completion::gemini_api_types::GenerateContentResponse {
    fn finished(&self) -> bool {
        self.candidates.first().is_some_and(|candidate| {
            matches!(
                candidate.finish_reason,
                Some(gemini::completion::gemini_api_types::FinishReason::Stop)
            )
        })
    }
}

#[derive(Clone)]
pub(super) struct TrackFinish<M> {
    inner: M,
    finished: Arc<AtomicBool>,
}

impl<M> TrackFinish<M> {
    pub(super) fn new(inner: M, finished: Arc<AtomicBool>) -> Self {
        Self { inner, finished }
    }
}

impl<M: CompletionModel> CompletionModel for TrackFinish<M>
where
    M::Response: Finished,
{
    type Response = M::Response;
    type StreamingResponse = M::StreamingResponse;
    type Client = M::Client;

    fn make(client: &Self::Client, model: impl Into<String>) -> Self {
        Self::new(M::make(client, model), Arc::new(AtomicBool::new(false)))
    }

    async fn completion(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse<Self::Response>, CompletionError> {
        let response = self.inner.completion(request).await?;
        self.finished
            .store(response.raw_response.finished(), Ordering::Relaxed);
        Ok(response)
    }

    async fn stream(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamingCompletionResponse<Self::StreamingResponse>, CompletionError> {
        self.inner.stream(request).await
    }
}
