use std::sync::Mutex;

use ai_usage::financial::RunId;
use ai_usage::{UsageEvent, UsageRecorder, UsageTracking};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use super::*;
use crate::domain::models::{BrainCaller, BrainModel};
use crate::domain::ports::ClaimedNotice;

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

/// Says how each claim settled.
struct Notices(Mutex<tokio::sync::mpsc::UnboundedSender<(bool, Vec<u32>)>>);

impl ScreenNotices for Notices {
    type Claim = u32;

    async fn claim(
        &self,
        _agent: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ClaimedNotice<u32>>, rootcause::Report> {
        Ok(Vec::new())
    }

    async fn delivered(&self, claims: Vec<u32>) {
        self.0.lock().unwrap().send((true, claims)).unwrap();
    }

    async fn returned(&self, claims: Vec<u32>) {
        self.0.lock().unwrap().send((false, claims)).unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn a_caller_that_stops_reading_counts_as_hung_up_and_the_answer_is_still_metered() {
    let (events, mut usage) = tokio::sync::mpsc::unbounded_channel();
    let (settled, mut settles) = tokio::sync::mpsc::unbounded_channel();
    let tasks = tokio_util::task::TaskTracker::new();
    let caller = BrainCaller {
        agent: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        team_id: uuid::Uuid::nil(),
        payer: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        telemetry_id: "agent-telemetry".to_owned(),
    };
    let mut meter = UsageMeter::begin(
        Arc::new(Recorder(events)),
        &caller,
        BrainModel::Gpt62Sol,
        RunId::default(),
        None,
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
        Some(Carried {
            notices: Arc::new(Notices(Mutex::new(settled))),
            claims: vec![7],
        }),
        &tasks,
        tracing::Span::none(),
        true,
    );

    // The caller keeps its connection but never reads.
    assert_eq!(settles.recv().await.unwrap(), (false, vec![7]));
    let event = usage.recv().await.unwrap();
    assert_eq!(event.model, "gpt-6.2-sol");
    drop(body);
}
