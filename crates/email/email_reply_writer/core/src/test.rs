use super::*;
use ai_billing_core::{AdmissionFuture, DenyReason};
use macro_user_id::cowlike::CowLike;
use std::sync::Mutex;

const FREE: &str = "google/free-model";
const PAID: &str = "anthropic/paid-model";
const RETIRED: &str = "anthropic/old-model";
const CATALOG: ModelCatalog = ModelCatalog {
    free: FREE,
    offered: &[PAID, FREE],
    current: |model| if model == RETIRED { PAID } else { model },
};

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned()
}

fn request(model: Option<&str>) -> WriteReplyRequest {
    WriteReplyRequest {
        thread_id: Uuid::nil(),
        subject: Some("Venues".to_owned()),
        messages: vec![
            ReplyMessage {
                from_owner: true,
                from_name: Some("Ada".to_owned()),
                written_on: NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
                text: "Could you shortlist three venues?".to_owned(),
            },
            ReplyMessage {
                from_owner: false,
                from_name: Some("Priya".to_owned()),
                written_on: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
                text: "Which one would you like?".to_owned(),
            },
        ],
        model: model.map(str::to_owned),
        trigger: ReplyTrigger::Click,
        instruction: None,
        current_draft: None,
    }
}

#[test]
fn writer_accepts_requests_from_each_email_service_version() {
    let legacy = serde_json::json!({
        "thread_id": Uuid::nil(),
        "messages": [],
        "trigger": "click"
    });
    let parsed: WriteReplyRequest = serde_json::from_value(legacy.clone()).unwrap();
    assert!(parsed.instruction.is_none());
    assert!(parsed.current_draft.is_none());

    for instruction in ["", "Make it shorter"] {
        let mut guided = legacy.clone();
        guided["instruction"] = instruction.into();
        guided["current_draft"] = "My current edits".into();
        let parsed: WriteReplyRequest = serde_json::from_value(guided).unwrap();
        assert_eq!(parsed.instruction.as_deref(), Some(instruction));
        assert_eq!(parsed.current_draft.as_deref(), Some("My current edits"));
    }
}

/// Replies with `reply` after `delay`, and keeps what it was asked and whether
/// its content was withheld from telemetry.
struct FakeModel {
    reply: Result<String, ()>,
    delay: Duration,
    calls: Mutex<Vec<(String, AiFeature)>>,
    withheld: Mutex<Vec<bool>>,
}

impl FakeModel {
    fn replying(reply: &str) -> Self {
        Self {
            reply: Ok(reply.to_owned()),
            delay: Duration::ZERO,
            calls: Mutex::new(Vec::new()),
            withheld: Mutex::new(Vec::new()),
        }
    }
}

impl ReplyModel for Arc<FakeModel> {
    async fn complete(
        &self,
        model: &str,
        _system: &str,
        _input: &str,
        usage: UsageContext,
    ) -> Result<String, WriteReplyError> {
        self.calls
            .lock()
            .unwrap()
            .push((model.to_owned(), usage.feature));
        self.withheld
            .lock()
            .unwrap()
            .push(genai_telemetry::content_withheld());
        tokio::time::sleep(self.delay).await;
        self.reply.clone().map_err(|()| WriteReplyError::Model)
    }
}

struct FakePlans(Result<bool, ()>);

#[async_trait::async_trait]
impl PaidPlans for FakePlans {
    async fn paid(&self, _: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        self.0.map_err(|()| rootcause::report!("plan unavailable"))
    }
}

/// Admits or denies everything, and keeps the features it was asked about.
struct FakeAdmission {
    deny: Option<AiAdmissionError>,
    asked: Mutex<Vec<AiFeature>>,
}

impl AiAdmissionService for FakeAdmission {
    fn admit<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'_>,
        feature: AiFeature,
    ) -> AdmissionFuture<'a> {
        self.asked.lock().unwrap().push(feature);
        let result = self.deny.map_or(Ok(()), Err);
        Box::pin(async move { result })
    }
}

fn service(
    model: &Arc<FakeModel>,
    paid: Result<bool, ()>,
    deny: Option<AiAdmissionError>,
) -> (ReplyWriterService<Arc<FakeModel>>, Arc<FakeAdmission>) {
    let admission = Arc::new(FakeAdmission {
        deny,
        asked: Mutex::new(Vec::new()),
    });
    let service = ReplyWriterService::new(
        Arc::clone(model),
        CATALOG,
        Arc::new(FakePlans(paid)),
        admission.clone(),
    );
    (service, admission)
}

#[tokio::test]
async fn a_draft_without_a_chosen_model_is_written_by_the_free_model_unbilled() {
    let model = Arc::new(FakeModel::replying("Hi Priya,\n\nThe Harbor Loft.\n\nAda"));
    let (service, admission) = service(&model, Ok(true), None);

    let written = service.write(owner(), request(None)).await.unwrap();

    assert_eq!(written.model, FREE);
    assert!(!written.billable);
    assert_eq!(written.text, "Hi Priya,\n\nThe Harbor Loft.\n\nAda");
    assert_eq!(
        *model.calls.lock().unwrap(),
        [(FREE.to_owned(), AiFeature::EmailDraftReplyFree)]
    );
    assert_eq!(
        *admission.asked.lock().unwrap(),
        [AiFeature::EmailDraftReplyFree]
    );
}

#[tokio::test]
async fn a_paid_plan_drafts_on_its_chosen_model_billed() {
    let model = Arc::new(FakeModel::replying("Sounds good."));
    let (service, admission) = service(&model, Ok(true), None);

    let written = service.write(owner(), request(Some(PAID))).await.unwrap();

    assert_eq!(written.model, PAID);
    assert!(written.billable);
    assert_eq!(
        *admission.asked.lock().unwrap(),
        [AiFeature::EmailDraftReply]
    );
}

#[tokio::test]
async fn a_retired_choice_runs_on_its_replacement() {
    let model = Arc::new(FakeModel::replying("Sounds good."));
    let (service, _) = service(&model, Ok(true), None);

    let written = service
        .write(owner(), request(Some(RETIRED)))
        .await
        .unwrap();

    assert_eq!(written.model, PAID);
}

#[tokio::test]
async fn a_chosen_model_off_the_plan_falls_back_to_the_free_model_unbilled() {
    for paid in [Ok(false), Err(())] {
        let model = Arc::new(FakeModel::replying("Sounds good."));
        let (service, admission) = service(&model, paid, None);

        let written = service.write(owner(), request(Some(PAID))).await.unwrap();

        assert_eq!(written.model, FREE, "plan {paid:?}");
        assert!(!written.billable);
        assert_eq!(
            *admission.asked.lock().unwrap(),
            [AiFeature::EmailDraftReplyFree]
        );
    }
}

#[tokio::test]
async fn a_model_outside_the_catalog_is_never_called() {
    let model = Arc::new(FakeModel::replying("Sounds good."));
    let (service, _) = service(&model, Ok(true), None);

    let written = service
        .write(owner(), request(Some("someone/else-model")))
        .await
        .unwrap();

    assert_eq!(written.model, FREE);
    assert!(!written.billable);
}

#[tokio::test]
async fn a_denied_admission_writes_nothing() {
    let model = Arc::new(FakeModel::replying("Sounds good."));
    let denied = AiAdmissionError::Denied(DenyReason::AllowanceExhausted);
    let (service, _) = service(&model, Ok(true), Some(denied));

    let error = service
        .write(owner(), request(Some(PAID)))
        .await
        .unwrap_err();

    assert!(matches!(error, WriteReplyError::Admission(e) if *e == denied));
    assert!(model.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_empty_answer_is_a_refusal() {
    let model = Arc::new(FakeModel::replying("  \n "));
    let (service, _) = service(&model, Ok(true), None);

    let error = service.write(owner(), request(None)).await.unwrap_err();

    assert!(matches!(error, WriteReplyError::Refused));
}

#[tokio::test]
async fn requests_outside_the_bounds_are_refused_before_the_model() {
    let model = Arc::new(FakeModel::replying("Sounds good."));
    let (service, _) = service(&model, Ok(true), None);
    let mut empty = request(None);
    empty.messages.clear();
    let mut long = request(None);
    long.messages[1].text = "x".repeat(MAX_MESSAGE_CHARS + 1);
    let mut many = request(None);
    many.messages = vec![many.messages[1].clone(); MAX_THREAD_MESSAGES + 1];

    let mut long_instruction = request(None);
    long_instruction.instruction = Some("x".repeat(4_001));
    let mut long_draft = request(None);
    long_draft.current_draft = Some("x".repeat(40_001));
    for invalid in [empty, long, many, long_instruction, long_draft] {
        let error = service.write(owner(), invalid).await.unwrap_err();
        assert!(matches!(error, WriteReplyError::InvalidRequest));
    }
    assert!(model.calls.lock().unwrap().is_empty());
}

#[test]
fn the_model_reads_who_wrote_each_message_and_which_to_answer() {
    let input = model_input(&request(None));

    assert_eq!(
        input,
        "Subject: Venues\n\n\
         Message 1 from Ada (the person), written 2026-11-30:\nCould you shortlist three venues?\n\n\
         Message 2 from Priya, written 2026-12-01 (the message to answer):\nWhich one would you like?\n\n"
    );
}

#[test]
fn a_reply_loses_the_fence_and_subject_line_a_model_wraps_it_in() {
    assert_eq!(
        clean_reply(
            "```text\nSubject: Re: Venues\nHi Priya,\n\nYes.\n```",
            false
        )
        .as_deref(),
        Some("Hi Priya,\n\nYes.")
    );
    assert_eq!(clean_reply("```\n```", false), None);
    assert_eq!(clean_reply("Subject: Re: Venues\n", false), None);
    assert_eq!(clean_reply("```\nSubject: Re: Venues\n```", false), None);
}

#[test]
fn a_reply_that_runs_on_is_cut_at_a_line_break() {
    let line = "word ".repeat(20);
    let long = std::iter::repeat_n(line.trim(), 200)
        .collect::<Vec<_>>()
        .join("\n");

    let cut = clean_reply(&long, false).unwrap();

    assert!(cut.chars().count() <= MAX_REPLY_CHARS);
    assert!(cut.ends_with("word"));
}

#[tokio::test]
async fn the_model_call_records_none_of_the_mail_on_its_spans() {
    let model = Arc::new(FakeModel::replying("Sounds good."));
    let (service, _) = service(&model, Ok(true), None);

    service.write(owner(), request(None)).await.unwrap();

    assert_eq!(*model.withheld.lock().unwrap(), [true]);
}

#[tokio::test(start_paused = true)]
async fn a_model_past_the_deadline_is_a_timeout() {
    let model = Arc::new(FakeModel {
        delay: MODEL_DEADLINE + Duration::from_secs(1),
        ..FakeModel::replying("Sounds good.")
    });
    let (service, _) = service(&model, Ok(true), None);

    let error = service.write(owner(), request(None)).await.unwrap_err();

    assert!(matches!(error, WriteReplyError::Timeout), "{error:?}");
}

/// A plan that takes `delay` to read.
struct SlowPlans(Duration);

#[async_trait::async_trait]
impl PaidPlans for SlowPlans {
    async fn paid(&self, _: &MacroUserIdStr<'static>) -> Result<bool, rootcause::Report> {
        tokio::time::sleep(self.0).await;
        Ok(true)
    }
}

#[tokio::test(start_paused = true)]
async fn the_deadline_counts_the_plan_check_too() {
    let model = Arc::new(FakeModel {
        delay: MODEL_DEADLINE - Duration::from_secs(5),
        ..FakeModel::replying("Sounds good.")
    });
    let service = ReplyWriterService::new(
        Arc::clone(&model),
        CATALOG,
        Arc::new(SlowPlans(Duration::from_secs(10))),
        Arc::new(FakeAdmission {
            deny: None,
            asked: Mutex::new(Vec::new()),
        }),
    );

    let error = service
        .write(owner(), request(Some(PAID)))
        .await
        .unwrap_err();

    assert!(matches!(error, WriteReplyError::Timeout), "{error:?}");
}

#[test]
fn the_model_reads_the_instruction_and_current_edits() {
    let mut parsed = request(None);
    parsed.instruction = Some("Make it shorter".into());
    parsed.current_draft = Some("My current unsaved draft".into());
    let input = model_input(&parsed);
    assert!(
        input.contains(
            "Current draft to rewrite (the person's own text):\nMy current unsaved draft"
        )
    );
    assert!(input.ends_with("The person's instruction:\nMake it shorter\n"));
}

#[test]
fn a_long_rewrite_is_preserved_or_refused_but_never_cut() {
    let written = "x".repeat(8_000);
    assert_eq!(
        clean_reply(&written, true).as_deref(),
        Some(written.as_str())
    );
    assert!(clean_reply(&"x".repeat(MAX_REWRITE_CHARS + 1), true).is_none());
}
