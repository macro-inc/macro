use super::*;
use macro_user_id::cowlike::CowLike;
use std::sync::{Arc, Mutex};

const MODEL: &str = "anthropic/claude-sonnet-5-5";
const AHEAD_MODEL: &str = "openai/gpt-6-luna";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|ada@example.com")
        .unwrap()
        .into_owned()
}

fn address(email: &str, name: Option<&str>) -> ReplyAddress {
    ReplyAddress {
        email: email.to_owned(),
        name: name.map(str::to_owned),
    }
}

fn at(day: u32) -> DateTime<Utc> {
    chrono::NaiveDate::from_ymd_opt(2026, 11, day)
        .unwrap()
        .and_hms_opt(9, 0, 0)
        .unwrap()
        .and_utc()
}

fn thread() -> ReplyThread {
    ReplyThread {
        thread_id: Uuid::from_u128(1),
        link_id: Uuid::from_u128(2),
        owner_email: "ada@example.com".to_owned(),
        subject: Some("Offsite venues".to_owned()),
        has_unsent_draft: false,
        messages: vec![
            ReplyThreadMessage {
                id: Uuid::from_u128(10),
                from_owner: true,
                from: Some(address("ada@example.com", Some("Ada"))),
                to: vec![address("priya@example.com", Some("Priya"))],
                cc: Vec::new(),
                written_at: at(29),
                text: "Could you shortlist three venues?".to_owned(),
            },
            ReplyThreadMessage {
                id: Uuid::from_u128(11),
                from_owner: false,
                from: Some(address("priya@example.com", Some("Priya"))),
                to: vec![
                    address("ADA@example.com", None),
                    address("sam@example.com", Some("Sam")),
                ],
                cc: vec![
                    address("priya@example.com", None),
                    address("jordan@example.com", None),
                    address("Sam@example.com", None),
                ],
                written_at: at(30),
                text: "Which one would you like?\n\nOn Sat, Ada wrote:\n> Could you shortlist"
                    .to_owned(),
            },
        ],
    }
}

#[derive(Default)]
struct Store {
    thread: Option<ReplyThread>,
    settings: DraftReplySettings,
    reply_draft: Option<Uuid>,
    ahead_today: u32,
}

impl DraftReplyStore for Arc<Mutex<Store>> {
    async fn settings(&self, _: &MacroUserIdStr<'_>) -> Result<DraftReplySettings, Report> {
        Ok(self.lock().unwrap().settings.clone())
    }

    async fn save_settings(
        &self,
        _: &MacroUserIdStr<'_>,
        settings: &DraftReplySettings,
    ) -> Result<(), Report> {
        self.lock().unwrap().settings = settings.clone();
        Ok(())
    }

    async fn owned_thread(
        &self,
        _: &MacroUserIdStr<'_>,
        thread_id: Uuid,
    ) -> Result<Option<ReplyThread>, Report> {
        Ok(self
            .lock()
            .unwrap()
            .thread
            .clone()
            .filter(|thread| thread.thread_id == thread_id))
    }

    async fn reply_draft_to(&self, _: Uuid, _: Uuid) -> Result<Option<Uuid>, Report> {
        Ok(self.lock().unwrap().reply_draft)
    }

    async fn ahead_drafts_since(
        &self,
        _: &MacroUserIdStr<'_>,
        _: DateTime<Utc>,
    ) -> Result<u32, Report> {
        Ok(self.lock().unwrap().ahead_today)
    }

    async fn origins(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Uuid,
    ) -> Result<Vec<DraftReplyOrigin>, Report> {
        Ok(Vec::new())
    }

    async fn mark_opened(&self, _: &MacroUserIdStr<'_>, _: Uuid) -> Result<bool, Report> {
        Ok(true)
    }
}

#[derive(Default)]
struct Writer {
    requests: Mutex<Vec<ReplyRequest>>,
    refuse: Option<fn() -> ReplyWriteError>,
}

impl ReplyWriter for Arc<Writer> {
    async fn write(
        &self,
        _: &MacroUserIdStr<'static>,
        request: &ReplyRequest,
    ) -> Result<WrittenReply, ReplyWriteError> {
        self.requests.lock().unwrap().push(request.clone());
        if let Some(refuse) = self.refuse {
            return Err(refuse());
        }
        Ok(WrittenReply {
            text: "Hi Priya,\n\nThe Harbor Loft <3.\nThanks!\n\nAda".to_owned(),
            model: request
                .model
                .as_ref()
                .map_or("google/gemini-4-hydrogen", DraftModelId::as_str)
                .to_owned(),
        })
    }
}

#[derive(Default)]
struct Saver {
    saved: Mutex<Vec<MacroReplyDraft>>,
    already: Option<Uuid>,
}

impl ReplyDraftSaver for Arc<Saver> {
    async fn save_reply_draft(
        &self,
        _: &MacroUserIdStr<'static>,
        draft: MacroReplyDraft,
    ) -> Result<SavedReplyDraft, SaveReplyDraftError> {
        if let Some(existing) = self.already {
            return Err(SaveReplyDraftError::DraftExists(existing));
        }
        self.saved.lock().unwrap().push(draft);
        Ok(SavedReplyDraft {
            draft_id: Uuid::from_u128(99),
            thread_id: Uuid::from_u128(1),
        })
    }
}

struct Rollout(bool);

impl DraftReplyRollout for Rollout {
    async fn enabled(&self, _: &MacroUserIdStr<'_>) -> bool {
        self.0
    }
}

struct Harness {
    store: Arc<Mutex<Store>>,
    writer: Arc<Writer>,
    saver: Arc<Saver>,
    service: DraftReplyService<Arc<Mutex<Store>>, Arc<Writer>, Arc<Saver>, Rollout>,
}

fn harness(store: Store, writer: Writer, saver: Saver, enabled: bool) -> Harness {
    let store = Arc::new(Mutex::new(store));
    let writer = Arc::new(writer);
    let saver = Arc::new(saver);
    let service = DraftReplyService::new(
        Arc::clone(&store),
        Arc::clone(&writer),
        Arc::clone(&saver),
        Rollout(enabled),
    );
    Harness {
        store,
        writer,
        saver,
        service,
    }
}

fn with_thread(settings: DraftReplySettings) -> Store {
    Store {
        thread: Some(thread()),
        settings,
        ..Store::default()
    }
}

fn model(id: &str) -> Option<DraftModelId> {
    Some(DraftModelId::try_from(id.to_owned()).unwrap())
}

#[tokio::test]
async fn a_click_saves_a_reply_all_draft_to_the_latest_message_on_the_click_model() {
    let settings = DraftReplySettings {
        click_model: model(MODEL),
        ahead_enabled: false,
        ahead_model: model(AHEAD_MODEL),
    };
    let h = harness(
        with_thread(settings),
        Writer::default(),
        Saver::default(),
        true,
    );

    let outcome = h
        .service
        .draft(user(), Uuid::from_u128(1), DraftReplyTrigger::Click, at(30))
        .await
        .unwrap();

    assert_eq!(
        outcome,
        DraftReplyOutcome::Created(SavedReplyDraft {
            draft_id: Uuid::from_u128(99),
            thread_id: Uuid::from_u128(1),
        })
    );
    let requests = h.writer.requests.lock().unwrap();
    assert_eq!(requests[0].model, model(MODEL));
    assert_eq!(requests[0].messages.len(), 2);
    assert_eq!(requests[0].messages[1].text, "Which one would you like?");
    let saved = h.saver.saved.lock().unwrap();
    let draft = &saved[0];
    assert_eq!(draft.replying_to_id, Uuid::from_u128(11));
    assert_eq!(draft.subject, "Re: Offsite venues");
    assert_eq!(draft.to, [address("priya@example.com", Some("Priya"))]);
    assert_eq!(
        draft.cc,
        [
            address("sam@example.com", Some("Sam")),
            address("jordan@example.com", None),
        ]
    );
    assert_eq!(
        draft.body_html,
        "<p>Hi Priya,</p><p>The Harbor Loft &lt;3.<br>Thanks!</p><p>Ada</p>"
    );
    assert_eq!(draft.trigger, DraftReplyTrigger::Click);
    assert_eq!(draft.model, MODEL);
}

#[tokio::test]
async fn a_message_with_a_reply_draft_keeps_it_and_writes_nothing() {
    let store = Store {
        reply_draft: Some(Uuid::from_u128(7)),
        ..with_thread(DraftReplySettings::default())
    };
    let h = harness(store, Writer::default(), Saver::default(), true);

    let outcome = h
        .service
        .draft(user(), Uuid::from_u128(1), DraftReplyTrigger::Click, at(30))
        .await
        .unwrap();

    assert_eq!(
        outcome,
        DraftReplyOutcome::Existing {
            draft_id: Uuid::from_u128(7)
        }
    );
    assert!(h.writer.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_draft_saved_while_the_model_wrote_wins() {
    let saver = Saver {
        already: Some(Uuid::from_u128(8)),
        ..Saver::default()
    };
    let h = harness(
        with_thread(DraftReplySettings::default()),
        Writer::default(),
        saver,
        true,
    );

    let outcome = h
        .service
        .draft(user(), Uuid::from_u128(1), DraftReplyTrigger::Click, at(30))
        .await
        .unwrap();

    assert_eq!(
        outcome,
        DraftReplyOutcome::Existing {
            draft_id: Uuid::from_u128(8)
        }
    );
}

#[tokio::test]
async fn ahead_of_time_drafts_follow_their_switch_their_model_and_the_daily_cap() {
    let on = DraftReplySettings {
        click_model: model(MODEL),
        ahead_enabled: true,
        ahead_model: model(AHEAD_MODEL),
    };
    let cases = [
        (
            with_thread(DraftReplySettings::default()),
            Some(SkipReason::AheadOff),
        ),
        (
            Store {
                ahead_today: AHEAD_DRAFTS_PER_DAY,
                ..with_thread(on.clone())
            },
            Some(SkipReason::DailyCap),
        ),
        (
            Store {
                thread: Some(ReplyThread {
                    has_unsent_draft: true,
                    ..thread()
                }),
                ..with_thread(on.clone())
            },
            Some(SkipReason::ThreadHasDraft),
        ),
        (
            Store {
                ahead_today: AHEAD_DRAFTS_PER_DAY - 1,
                ..with_thread(on.clone())
            },
            None,
        ),
    ];

    for (store, skipped) in cases {
        let h = harness(store, Writer::default(), Saver::default(), true);

        let outcome = h
            .service
            .draft(user(), Uuid::from_u128(1), DraftReplyTrigger::Ahead, at(30))
            .await
            .unwrap();

        match skipped {
            Some(reason) => {
                assert_eq!(outcome, DraftReplyOutcome::Skipped(reason));
                assert!(h.writer.requests.lock().unwrap().is_empty());
            }
            None => {
                assert!(matches!(outcome, DraftReplyOutcome::Created(_)));
                let requests = h.writer.requests.lock().unwrap();
                assert_eq!(requests[0].model, model(AHEAD_MODEL));
                assert_eq!(requests[0].trigger, DraftReplyTrigger::Ahead);
                assert_eq!(
                    h.saver.saved.lock().unwrap()[0].trigger,
                    DraftReplyTrigger::Ahead
                );
            }
        }
    }
}

#[tokio::test]
async fn nothing_is_drafted_while_draft_reply_is_off_or_for_a_thread_not_owned() {
    let off = harness(
        with_thread(DraftReplySettings::default()),
        Writer::default(),
        Saver::default(),
        false,
    );
    assert!(matches!(
        off.service
            .draft(user(), Uuid::from_u128(1), DraftReplyTrigger::Click, at(30))
            .await,
        Err(DraftReplyError::Disabled)
    ));

    let elsewhere = harness(Store::default(), Writer::default(), Saver::default(), true);
    assert!(matches!(
        elsewhere
            .service
            .draft(user(), Uuid::from_u128(1), DraftReplyTrigger::Click, at(30))
            .await,
        Err(DraftReplyError::ThreadNotFound)
    ));
    assert!(off.writer.requests.lock().unwrap().is_empty());
    assert!(elsewhere.writer.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_used_up_allowance_saves_nothing() {
    let writer = Writer {
        refuse: Some(|| ReplyWriteError::UsageLimit {
            code: "ai_allowance_exhausted".to_owned(),
            message: "AI usage limit reached.".to_owned(),
        }),
        ..Writer::default()
    };
    let h = harness(
        with_thread(DraftReplySettings::default()),
        writer,
        Saver::default(),
        true,
    );

    let error = h
        .service
        .draft(user(), Uuid::from_u128(1), DraftReplyTrigger::Click, at(30))
        .await
        .unwrap_err();

    assert!(
        matches!(error, DraftReplyError::UsageLimit { code, .. } if code == "ai_allowance_exhausted")
    );
    assert!(h.saver.saved.lock().unwrap().is_empty());
}

#[tokio::test]
async fn settings_round_trip() {
    let h = harness(Store::default(), Writer::default(), Saver::default(), true);
    let settings = DraftReplySettings {
        click_model: model(MODEL),
        ahead_enabled: true,
        ahead_model: None,
    };

    h.service
        .save_settings(&user(), settings.clone())
        .await
        .unwrap();

    assert_eq!(h.service.settings(&user()).await.unwrap(), settings);
    assert_eq!(h.store.lock().unwrap().settings, settings);
}

#[test]
fn a_follow_up_to_the_persons_own_message_goes_to_the_same_people() {
    let mut thread = thread();
    thread.messages.truncate(1);

    let (to, cc) = reply_recipients(&thread);

    assert_eq!(to, [address("priya@example.com", Some("Priya"))]);
    assert!(cc.is_empty());
}

#[test]
fn a_reply_subject_has_one_re() {
    assert_eq!(reply_subject(Some("Venues")), "Re: Venues");
    assert_eq!(reply_subject(Some("RE: Venues")), "RE: Venues");
    assert_eq!(reply_subject(Some(" re:Venues ")), "re:Venues");
    assert_eq!(reply_subject(None), "Re: ");
}

#[test]
fn the_writer_reads_only_the_newest_messages() {
    let mut thread = thread();
    let message = thread.messages[1].clone();
    thread.messages = (0..CONTEXT_MESSAGES as u128 + 3)
        .map(|i| ReplyThreadMessage {
            id: Uuid::from_u128(100 + i),
            ..message.clone()
        })
        .collect();

    let context = context_messages(&thread);

    assert_eq!(context.len(), CONTEXT_MESSAGES);
}

#[test]
fn a_model_id_is_provider_slash_model() {
    assert!(DraftModelId::try_from(MODEL.to_owned()).is_ok());
    for invalid in ["", "sonnet", "/model", "anthropic/", "anthropic/a b"] {
        assert!(
            DraftModelId::try_from(invalid.to_owned()).is_err(),
            "{invalid}"
        );
    }
}
