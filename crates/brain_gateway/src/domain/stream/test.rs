use std::sync::Arc;

use ai_usage::financial::RunId;
use ai_usage::{UsageEvent, UsageRecorder, UsageTracking};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;
use crate::domain::models::{BrainCaller, BrainModel};

const AGENT: &str = "macro|sam-rivera-abc123@agents.macro.invalid";
const DELTA: &str = "event: response.output_text.delta\n\
data: {\"type\":\"response.output_text.delta\",\"delta\":\"hi\"}\n\
\n";
const COMPLETED: &str = "event: response.completed\n\
data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_1\",\"status\":\"completed\",\"service_tier\":\"default\",\"usage\":{\"input_tokens\":30,\"output_tokens\":5,\"total_tokens\":35}}}\n\
\n";

struct Recorder(tokio::sync::mpsc::UnboundedSender<UsageEvent>);

impl UsageRecorder for Recorder {
    fn tracking(&self) -> Option<Arc<dyn UsageTracking>> {
        None
    }

    fn record(&self, event: UsageEvent) {
        self.0.send(event).unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn a_caller_that_stops_reading_counts_as_hung_up_and_the_answer_is_still_metered() {
    let (events, mut usage) = tokio::sync::mpsc::unbounded_channel();
    let tasks = tokio_util::task::TaskTracker::new();
    let caller = BrainCaller {
        agent: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        team_id: uuid::Uuid::nil(),
        telemetry_id: "agent-telemetry".to_owned(),
    };
    let mut meter = UsageMeter::begin(
        Arc::new(Recorder(events)),
        &caller,
        BrainModel::Gpt62Sol,
        RunId::default(),
        tasks.clone(),
        tracing::Span::none(),
    )
    .await;
    meter.answered(None);
    // More chunks than fit between the provider and the caller.
    let chunks: Vec<Result<Bytes, WireError>> =
        std::iter::repeat_n(DELTA, 3 * STREAM_BUFFER_CHUNKS)
            .chain([COMPLETED])
            .map(|chunk| Ok(Bytes::from_static(chunk.as_bytes())))
            .collect();

    let body = streamed(
        Box::pin(futures::stream::iter(chunks)),
        meter,
        &tasks,
        tracing::Span::none(),
        true,
    );

    // The caller keeps its connection but never reads: once it counts as
    // hung up, the rest is drained and the answer metered.
    let event = usage.recv().await.unwrap();
    assert_eq!(event.model, "gpt-6.2-sol");
    drop(body);
}
