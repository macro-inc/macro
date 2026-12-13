use super::super::test::*;
use super::*;
use async_trait::async_trait;
use chrono::{TimeZone as _, Utc};
use messages_core::api::MockMessageServiceApi;
use std::sync::Mutex;

struct Responder {
    prompts: Mutex<Vec<String>>,
    revoke: Option<Arc<Access>>,
    result: &'static str,
}

#[async_trait]
impl AgentResponder for Responder {
    async fn respond(&self, user_id: &str, prompt: String) -> anyhow::Result<String> {
        assert_eq!(user_id, user().as_ref());
        self.prompts.lock().unwrap().push(prompt);
        if let Some(access) = &self.revoke {
            access.revoke();
        }
        if self.result == "error" {
            anyhow::bail!("model error");
        }
        Ok(self.result.into())
    }
}

fn responder(result: &'static str) -> Arc<Responder> {
    Arc::new(Responder {
        prompts: Mutex::new(vec![]),
        revoke: None,
        result,
    })
}

struct FixedTimeZones(Option<&'static str>);

#[async_trait]
impl UserTimeZones for FixedTimeZones {
    async fn time_zone(&self, _user_id: &str) -> Option<String> {
        self.0.map(str::to_string)
    }
}

fn eastern_time_zones() -> Arc<FixedTimeZones> {
    Arc::new(FixedTimeZones(Some("America/New_York")))
}

fn handler(
    api: MockMessageServiceApi,
    access: Arc<Access>,
    responder: Arc<Responder>,
) -> MacroAiHandler<Responder, FixedTimeZones> {
    handler_with_marks(api, access, responder, Marks::none())
}

fn handler_with_marks(
    api: MockMessageServiceApi,
    access: Arc<Access>,
    responder: Arc<Responder>,
    marks: Arc<Marks>,
) -> MacroAiHandler<Responder, FixedTimeZones> {
    MacroAiHandler::new(
        Arc::new(api),
        access,
        responder,
        eastern_time_zones(),
        marks,
    )
}

fn invocation(trigger: &messages_core::models::Message) -> BotEvent {
    BotEvent {
        trigger: BotTrigger::Mention,
        message: event(trigger),
        reply_thread_id: trigger.root_id(),
        requesting_user: user(),
    }
}

fn expect_placeholder(api: &mut MockMessageServiceApi) {
    api.expect_post().once().returning(|access, input| {
        assert_eq!(
            access.get_authenticated_bot_auth().unwrap().bot_id(),
            bot_id::MACRO_AI_BOT_ID
        );
        assert_eq!(access.acting_user_id(), Some(&user()));
        assert_eq!(input.attribution, MessageAttribution::ActingUser);
        assert_eq!(input.thread_id, Some(Uuid::from_u128(1)));
        assert_eq!(
            input.notification_policy,
            PostMessageNotificationPolicy::Silent
        );
        assert_eq!(input.content, THINKING_MESSAGE);
        Ok(message(3, input.thread_id, &input.content))
    });
}

#[tokio::test]
async fn rejected_responses_never_call_the_provider_and_explicit_requests_show_the_failure() {
    for failure in admission_failures() {
        for trigger_kind in [BotTrigger::Mention, BotTrigger::Inferred] {
            let trigger = message(1, None, "help with this");
            let mut event = invocation(&trigger);
            event.trigger = trigger_kind;
            let mut api = MockMessageServiceApi::new();
            configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
            if trigger_kind == BotTrigger::Mention {
                api.expect_post().once().returning(move |access, input| {
                    assert_eq!(access.acting_user_id(), Some(&user()));
                    assert!(input.content.contains(failure.code()));
                    assert!(input.content.contains(&failure.to_string()));
                    assert!(!input.content.contains(THINKING_MESSAGE));
                    assert_eq!(
                        input.notification_policy,
                        PostMessageNotificationPolicy::Default
                    );
                    Ok(message(2, input.thread_id, &input.content))
                });
            }
            let responder = responder("must not run");
            let admission = Admission::new(Err(failure));
            handler(api, Arc::new(Access::default()), responder.clone())
                .with_admission(admission.clone())
                .handle(&event)
                .await
                .expect("quota failures are handled, not redelivered");
            assert!(responder.prompts.lock().unwrap().is_empty());
            assert_eq!(admission.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        }
    }
}

#[tokio::test]
async fn document_invocation_reads_its_thread_and_delivers_a_bot_reply_with_comment_policy() {
    let root = message(1, None, "Selected paragraph discussion");
    let trigger = message(2, Some(root.id), "@macro explain this");
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(root, vec![trigger.clone()]));
    expect_placeholder(&mut api);
    api.expect_patch().once().returning(|access, id, input| {
        assert_eq!(access.entity().entity_id, parent().entity_id());
        assert_eq!(id, Uuid::from_u128(3));
        assert_eq!(input.content.as_deref(), Some("the answer"));
        assert_eq!(
            input.notification_policy,
            PatchMessageNotificationPolicy::NotifyAsPostedMessage
        );
        Ok(message(
            3,
            Some(Uuid::from_u128(1)),
            input.content.as_deref().unwrap(),
        ))
    });
    let responder = responder("the answer");
    let admission = Admission::new(Ok(()));
    handler(api, Arc::new(Access::default()), responder.clone())
        .with_admission(admission.clone())
        .handle(&invocation(&trigger))
        .await
        .unwrap();
    assert_eq!(admission.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    let prompts = responder.prompts.lock().unwrap();
    assert!(prompts[0].contains("discussion-document"));
    assert!(prompts[0].contains("mentioned you (@macro) in a document discussion."));
    assert!(prompts[0].contains("Selected paragraph discussion"));
    assert!(prompts[0].contains(MENTION_TRIGGER_MARKER));
    assert!(!prompts[0].contains("<channel_background>"));
    assert!(prompts[0].ends_with("Reply to person."));
}

#[tokio::test]
async fn root_comment_is_valid_agent_context_before_any_replies_exist() {
    let trigger = message(1, None, "@macro help with this document");
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
    let prompt = handler(api, Arc::new(Access::default()), responder("reply"))
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap();
    assert_eq!(prompt.matches("@macro help with this document").count(), 1);
    assert!(prompt.contains("<thread>"));
}

#[tokio::test]
async fn call_mentions_use_the_same_call_thread_for_context_and_replies() {
    for is_first_message in [true, false] {
        let parent = MessageParent::Call(Uuid::from_u128(1));
        let mut root = message(1, None, "Call agenda");
        root.parent = parent.clone();
        let mut trigger = if is_first_message {
            message(1, None, "@macro help with this call")
        } else {
            message(2, Some(root.id), "@macro help with this call")
        };
        trigger.parent = parent.clone();
        let history = if is_first_message {
            thread(trigger.clone(), vec![])
        } else {
            thread(root, vec![trigger.clone()])
        };
        let mut api = MockMessageServiceApi::new();
        configure_reads(&mut api, &trigger, history);
        let reply_parent = parent.clone();
        api.expect_post().once().returning(move |access, input| {
            assert_eq!(
                access.entity().entity_type,
                reply_parent.access_entity_type()
            );
            assert_eq!(access.entity().entity_id, reply_parent.entity_id());
            assert_eq!(access.acting_user_id(), Some(&user()));
            assert_eq!(input.thread_id, Some(Uuid::from_u128(1)));
            assert_eq!(input.content, THINKING_MESSAGE);
            let mut reply = message(3, input.thread_id, &input.content);
            reply.parent = reply_parent.clone();
            Ok(reply)
        });
        api.expect_patch()
            .once()
            .returning(move |access, id, input| {
                assert_eq!(access.entity().entity_id, parent.entity_id());
                assert_eq!(id, Uuid::from_u128(3));
                assert_eq!(input.content.as_deref(), Some("the call answer"));
                let mut reply = message(3, Some(Uuid::from_u128(1)), "the call answer");
                reply.parent = parent.clone();
                Ok(reply)
            });
        let responder = responder("the call answer");
        handler(api, Arc::new(Access::default()), responder.clone())
            .handle(&invocation(&trigger))
            .await
            .unwrap();
        let prompts = responder.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 1);
        assert!(prompts[0].contains("mentioned you (@macro) in a call chat."));
        assert!(prompts[0].contains("<thread>"));
        assert!(!prompts[0].contains("<channel_context>"));
        assert_eq!(prompts[0].matches("@macro help with this call").count(), 1);
        if !is_first_message {
            assert!(prompts[0].contains("Call agenda"));
        }
    }
}

#[tokio::test]
async fn an_anchored_discussion_names_the_text_it_marks() {
    let trigger = message(1, None, "@macro what is this anchored to?");
    let mut api = MockMessageServiceApi::new();
    configure_reads(
        &mut api,
        &trigger,
        marked_thread(
            trigger.clone(),
            Some("backfills the ledger from the archive"),
        ),
    );
    let prompt = handler(api, Arc::new(Access::default()), responder("reply"))
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap();
    assert!(prompt.contains("<anchor mark=\"00000000-0000-0000-0000-0000000000aa\">"));
    assert!(prompt.contains("backfills the ledger from the archive"));
    // The snapshot is dated, and the prompt says so rather than implying it is current.
    assert!(prompt.contains("the document may have changed since"));
}

#[tokio::test]
async fn a_discussion_with_no_marked_text_claims_no_anchor() {
    let trigger = message(1, None, "@macro help with this document");
    let mut api = MockMessageServiceApi::new();
    // Anchored before snapshots existed, and the live lookup finds nothing.
    configure_reads(&mut api, &trigger, marked_thread(trigger.clone(), None));
    let prompt = handler(api, Arc::new(Access::default()), responder("reply"))
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap();
    assert!(!prompt.contains("<anchor"));
}

#[tokio::test]
async fn a_discussion_older_than_snapshots_reads_its_mark_from_the_document() {
    let trigger = message(1, None, "@macro what is this anchored to?");
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, marked_thread(trigger.clone(), None));
    let marks = Arc::new(Marks(Ok(Some(MarkedPassage {
        marked_text: "backfills the ledger".to_owned(),
        surrounding_text: "The second stage backfills the ledger from the archive.".to_owned(),
    }))));
    let prompt = handler_with_marks(api, Arc::new(Access::default()), responder("reply"), marks)
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap();
    assert!(prompt.contains("as the document reads now"));
    assert!(prompt.contains("Marked text: backfills the ledger\n"));
    assert!(prompt.contains("The second stage backfills the ledger from the archive."));
    assert!(!prompt.contains("When the discussion was started"));
}

#[tokio::test]
async fn an_edited_mark_shows_both_what_it_covers_now_and_what_it_covered() {
    let trigger = message(1, None, "@macro what is this anchored to?");
    let mut api = MockMessageServiceApi::new();
    configure_reads(
        &mut api,
        &trigger,
        marked_thread(trigger.clone(), Some("backfills the ledger")),
    );
    let marks = Arc::new(Marks(Ok(Some(MarkedPassage {
        marked_text: "rebuilds the ledger".to_owned(),
        surrounding_text: "The second stage rebuilds the ledger.".to_owned(),
    }))));
    let prompt = handler_with_marks(api, Arc::new(Access::default()), responder("reply"), marks)
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap();
    assert!(prompt.contains("Marked text: rebuilds the ledger\n"));
    assert!(prompt.contains("When the discussion was started it read: backfills the ledger"));
}

#[tokio::test]
async fn a_failed_live_lookup_falls_back_to_the_snapshot() {
    let trigger = message(1, None, "@macro what is this anchored to?");
    let mut api = MockMessageServiceApi::new();
    configure_reads(
        &mut api,
        &trigger,
        marked_thread(trigger.clone(), Some("backfills the ledger")),
    );
    let prompt = handler_with_marks(
        api,
        Arc::new(Access::default()),
        responder("reply"),
        Arc::new(Marks(Err("lexical unavailable"))),
    )
    .build_prompt(&invocation(&trigger))
    .await
    .unwrap();
    assert!(prompt.contains("backfills the ledger"));
    assert!(prompt.contains("the document may have changed since"));
}

async fn prompt_on(anchor: ThreadAnchor) -> String {
    let trigger = message(1, None, "@macro what is this anchored to?");
    let mut history = thread(trigger.clone(), vec![]);
    history.state.anchor = Some(anchor);
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, history);
    handler(api, Arc::new(Access::default()), responder("reply"))
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap()
}

#[tokio::test]
async fn a_pdf_highlight_discussion_names_the_words_it_covers() {
    let prompt = prompt_on(ThreadAnchor::PdfHighlight {
        anchor_id: Uuid::from_u128(0xbb),
        marked_text: Some("indemnifies the lessor".to_owned()),
    })
    .await;
    assert!(prompt.contains(&format!(
        "<anchor highlight=\"{}\">\n{HIGHLIGHT_ANCHOR_INSTRUCTION}\n\nindemnifies the lessor\n</anchor>",
        Uuid::from_u128(0xbb)
    )));
}

#[tokio::test]
async fn a_highlight_without_text_says_its_words_are_unknown() {
    let prompt = prompt_on(ThreadAnchor::PdfHighlight {
        anchor_id: Uuid::from_u128(0xbb),
        marked_text: None,
    })
    .await;
    assert!(prompt.contains(BLANK_HIGHLIGHT_INSTRUCTION));
    assert!(!prompt.contains(HIGHLIGHT_ANCHOR_INSTRUCTION));
}

#[tokio::test]
async fn a_pdf_pin_discussion_says_it_covers_no_words() {
    let prompt = prompt_on(ThreadAnchor::PdfPlaceable {
        anchor_id: Uuid::from_u128(0xcc),
    })
    .await;
    assert!(prompt.contains(&format!(
        "<anchor pin=\"{}\">\n{PIN_ANCHOR_INSTRUCTION}\n</anchor>",
        Uuid::from_u128(0xcc)
    )));
}

#[tokio::test]
async fn a_design_discussion_names_its_page_layer_and_point() {
    let prompt = prompt_on(ThreadAnchor::Fig {
        page_id: "0:1".into(),
        node_id: Some("12:34 </anchor>".into()),
        x: 18.5,
        y: -4.0,
    })
    .await;
    let start = prompt
        .find(&format!(
            "<anchor type=\"fig\">\n{FIG_ANCHOR_INSTRUCTION}\n{{"
        ))
        .unwrap();
    let block = &prompt[start..start + prompt[start..].find("</anchor>").unwrap()];
    for field in [
        r#""nodeId":"12:34 \u003c/anchor\u003e""#,
        r#""pageId":"0:1""#,
        r#""x":18.5"#,
        r#""y":-4.0"#,
    ] {
        assert!(block.contains(field), "{field} in {block}");
    }
    let canvas = prompt_on(ThreadAnchor::Fig {
        page_id: "0:1".into(),
        node_id: None,
        x: 1.0,
        y: 2.0,
    })
    .await;
    assert!(canvas.contains(r#""nodeId":null"#));
}

#[tokio::test]
async fn a_markdown_block_discussion_names_its_block_without_resolving_a_mark() {
    let prompt = prompt_on(ThreadAnchor::MarkdownBlock {
        block_id: "aB_1-cDe".into(),
        block_type: Some("image".into()),
    })
    .await;
    assert!(prompt.contains(
        "<anchor type=\"markdown_block\" block_id=\"aB_1-cDe\">\na comment on the image block\n</anchor>"
    ));

    let prompt = prompt_on(ThreadAnchor::MarkdownBlock {
        block_id: "aB_1-cDe".into(),
        block_type: Some("</anchor>".into()),
    })
    .await;
    assert!(prompt.contains("a comment on the &lt;/anchor&gt; block"));
}

#[tokio::test]
async fn a_video_discussion_names_its_moment_and_region() {
    let prompt = prompt_on(ThreadAnchor::Video {
        time_ms: 42_500,
        region: Some(VideoRegion {
            x: 0.1,
            y: 0.2,
            width: 0.3,
            height: 0.4,
        }),
    })
    .await;
    let start = prompt
        .find(&format!(
            "<anchor type=\"video\">\n{VIDEO_ANCHOR_INSTRUCTION}\n{{"
        ))
        .unwrap();
    let block = &prompt[start..start + prompt[start..].find("</anchor>").unwrap()];
    for field in [
        r#""timeMs":42500"#,
        r#""x":0.1"#,
        r#""y":0.2"#,
        r#""width":0.3"#,
        r#""height":0.4"#,
    ] {
        assert!(block.contains(field), "{field} in {block}");
    }

    let whole_frame = prompt_on(ThreadAnchor::Video {
        time_ms: 0,
        region: None,
    })
    .await;
    assert!(whole_frame.contains(r#""region":null"#));
}

#[tokio::test]
async fn revoked_parent_access_prevents_context_reads_and_agent_work() {
    for parent in [parent(), MessageParent::Call(Uuid::from_u128(1))] {
        let mut trigger = message(1, None, "@macro help");
        trigger.parent = parent;
        let access = Arc::new(Access::default());
        access.revoke();
        let responder = responder("reply");
        let handler = handler(MockMessageServiceApi::new(), access, responder.clone());
        assert!(handler.handle(&invocation(&trigger)).await.is_err());
        assert!(responder.prompts.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn revocation_while_model_runs_prevents_answer_delivery() {
    for parent in [parent(), MessageParent::Call(Uuid::from_u128(1))] {
        let mut trigger = message(1, None, "@macro help");
        trigger.parent = parent;
        let mut api = MockMessageServiceApi::new();
        configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
        expect_placeholder(&mut api);
        let access = Arc::new(Access::default());
        let responder = Arc::new(Responder {
            prompts: Mutex::new(vec![]),
            revoke: Some(access.clone()),
            result: "private answer",
        });
        assert!(
            handler(api, access, responder)
                .handle(&invocation(&trigger))
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn deleted_placeholder_does_not_recreate_a_response() {
    let trigger = message(1, None, "@macro help");
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
    expect_placeholder(&mut api);
    api.expect_patch()
        .once()
        .returning(|_, _, _| Err(MessageError::NotFound));
    handler(api, Arc::new(Access::default()), responder("answer"))
        .handle(&invocation(&trigger))
        .await
        .unwrap();
}

#[tokio::test]
async fn responder_failure_still_replaces_the_placeholder_with_a_fallback() {
    let trigger = message(1, None, "@macro help");
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
    expect_placeholder(&mut api);
    api.expect_patch().once().returning(|_, id, input| {
        assert_eq!(input.content.as_deref(), Some(ERROR_FALLBACK));
        Ok(message(
            3,
            Some(Uuid::from_u128(1)),
            &input.content.unwrap(),
        ))
        .map(|mut m| {
            m.id = id;
            m
        })
    });
    handler(api, Arc::new(Access::default()), responder("error"))
        .handle(&invocation(&trigger))
        .await
        .unwrap();
}

#[tokio::test]
async fn inference_prompt_describes_a_follow_up_without_claiming_a_mention() {
    let root = message(1, None, "initial question");
    let trigger = message(2, Some(root.id), "what about tomorrow?");
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(root, vec![trigger.clone()]));
    let mut event = invocation(&trigger);
    event.trigger = BotTrigger::Inferred;
    let prompt = handler(api, Arc::new(Access::default()), responder("reply"))
        .build_prompt(&event)
        .await
        .unwrap();
    assert!(prompt.contains("replied in a document discussion you are part of."));
    assert!(prompt.contains(INFERRED_TRIGGER_MARKER));
    assert!(!prompt.contains(MENTION_TRIGGER_MARKER));
}

#[tokio::test]
async fn channel_context_keeps_other_threads_as_background() {
    let parent = MessageParent::Channel(Uuid::from_u128(900));
    let mut root = message(1, None, "thread subject");
    root.parent = parent.clone();
    let mut trigger = message(2, Some(root.id), "@macro explain this");
    trigger.parent = parent.clone();
    let mut nearby = message(4, None, "unrelated channel background");
    nearby.parent = parent;
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(root, vec![trigger.clone()]));
    api.expect_preceding()
        .once()
        .returning(move |_, _, _| Ok(vec![nearby.clone()]));
    let prompt = handler(api, Arc::new(Access::default()), responder("reply"))
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap();
    assert!(prompt.contains("mentioned you (@macro) in a channel thread."));
    assert!(
        prompt.find("thread subject").unwrap()
            < prompt.find("unrelated channel background").unwrap()
    );
    assert!(prompt.contains("<channel_background>"));
}

#[tokio::test]
async fn top_level_channel_mention_marks_the_trigger_inline_in_channel_context() {
    let parent = MessageParent::Channel(Uuid::from_u128(900));
    let mut trigger = message(2, None, "@macro help");
    trigger.parent = parent.clone();
    let mut before = message(1, None, "before");
    before.parent = parent;
    before.sender_id = channel_sender::ChannelSender::new_from_user(
        "macro|alice@example.com".to_string().try_into().unwrap(),
    );
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
    api.expect_preceding()
        .once()
        .returning(move |_, id, limit| {
            assert_eq!(id, Uuid::from_u128(2));
            assert_eq!(limit, CONTEXT_MESSAGES_BEFORE);
            Ok(vec![before.clone()])
        });
    let prompt = handler(api, Arc::new(Access::default()), responder("reply"))
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap();

    assert!(prompt.contains("mentioned you (@macro) in a channel."));
    assert!(prompt.contains("<channel_context>"));
    assert!(prompt.contains("alice: before"));
    assert!(prompt.contains("person [this message mentioned you]: @macro help"));
    // The trigger appears once, inline, not repeated at the end.
    assert_eq!(prompt.matches("@macro help").count(), 1);
    assert!(!prompt.contains("<thread>"));
    assert!(prompt.ends_with("Reply to person."));
}

#[tokio::test]
async fn unavailable_context_blocks_instead_of_prompting_from_an_unverified_event() {
    let trigger = message(1, None, "@macro help");
    let mut api = MockMessageServiceApi::new();
    api.expect_get()
        .once()
        .returning(|_, _| Err(MessageError::NotFound));
    let responder = responder("reply");
    let handler = handler(api, Arc::new(Access::default()), responder.clone());
    assert!(handler.handle(&invocation(&trigger)).await.is_err());
    assert!(responder.prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_trigger_that_moved_threads_or_changed_author_is_not_prompted() {
    let trigger = message(1, None, "@macro help");
    let mut relocated = trigger.clone();
    relocated.sender_id = channel_sender::ChannelSender::new_from_user(
        "macro|someone-else@example.com"
            .to_string()
            .try_into()
            .unwrap(),
    );
    let mut api = MockMessageServiceApi::new();
    api.expect_get()
        .once()
        .returning(move |_, _| Ok(relocated.clone()));
    let responder = responder("reply");
    let handler = handler(api, Arc::new(Access::default()), responder.clone());
    assert!(handler.handle(&invocation(&trigger)).await.is_err());
    assert!(responder.prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn prompt_carries_the_current_time_in_the_users_zone() {
    let trigger = message(1, None, "@macro help");
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
    let prompt = handler(api, Arc::new(Access::default()), responder("reply"))
        .build_prompt(&invocation(&trigger))
        .await
        .unwrap();

    assert!(prompt.contains("<current_time>"));
    assert!(prompt.contains("America/New_York, the user's own time zone"));
    assert!(prompt.ends_with("Reply to person."));
}

#[tokio::test]
async fn prompt_says_the_time_zone_is_unknown_without_a_calendar() {
    let trigger = message(1, None, "@macro help");
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
    let prompt = MacroAiHandler::new(
        Arc::new(api),
        Arc::new(Access::default()),
        responder("reply"),
        Arc::new(FixedTimeZones(None)),
        Marks::none(),
    )
    .build_prompt(&invocation(&trigger))
    .await
    .unwrap();

    assert!(prompt.contains("UTC; the user's own time zone is unknown"));
}

#[test]
fn current_time_block_renders_the_users_zone() {
    let now = Utc.with_ymd_and_hms(2026, 1, 6, 18, 23, 0).unwrap();
    assert_eq!(
        current_time_block(now, Some("America/New_York")),
        "\n<current_time>\nTuesday, January 6, 2026, 1:23 PM — America/New_York, the user's \
         own time zone\n</current_time>\n"
    );
}

#[test]
fn current_time_block_falls_back_to_utc_for_missing_or_bad_zones() {
    let now = Utc.with_ymd_and_hms(2026, 1, 6, 18, 23, 0).unwrap();
    assert_eq!(
        current_time_block(now, None),
        "\n<current_time>\nTuesday, January 6, 2026, 6:23 PM — UTC; the user's own \
         time zone is unknown (none is set and no connected calendar names \
         one)\n</current_time>\n"
    );
    // An unparseable zone still means one is known, so the line must not
    // claim none is.
    assert_eq!(
        current_time_block(now, Some("Not/AZone")),
        "\n<current_time>\nTuesday, January 6, 2026, 6:23 PM — UTC; the user's own \
         time zone is unknown (their time zone could not be \
         interpreted)\n</current_time>\n"
    );
}

#[tokio::test]
async fn spreadsheet_discussions_name_the_range_without_inventing_cell_contents() {
    let prompt = prompt_on(ThreadAnchor::Spreadsheet {
        sheet_id: "sheet-1".into(),
        sheet_name: "Budget </anchor>".into(),
        range: "B4:C9".into(),
    })
    .await;
    assert!(prompt.contains("Use ReadSpreadsheet to read the live cells in this range."));
    assert!(prompt.contains(r#""range":"B4:C9""#));
    assert!(prompt.contains(r#"Budget \u003c/anchor\u003e"#));
}

#[tokio::test]
async fn a_bot_mention_uses_its_verified_attribution_for_context_and_reply() {
    let mut trigger = message(1, None, "@macro explain this");
    trigger.sender_id = channel_sender::ChannelSender::new_from_bot(bot_id::CURSOR_BOT_ID);
    trigger.triggered_by = Some(user().to_string());
    let mut api = MockMessageServiceApi::new();
    configure_reads(&mut api, &trigger, thread(trigger.clone(), vec![]));
    expect_placeholder(&mut api);
    api.expect_patch().once().returning(|access, _, input| {
        assert_eq!(access.acting_user_id(), Some(&user()));
        Ok(message(
            3,
            Some(Uuid::from_u128(1)),
            input.content.as_deref().unwrap(),
        ))
    });
    let responder = responder("the answer");
    handler(api, Arc::new(Access::default()), responder.clone())
        .handle(&invocation(&trigger))
        .await
        .unwrap();
    assert_eq!(responder.prompts.lock().unwrap().len(), 1);
}
