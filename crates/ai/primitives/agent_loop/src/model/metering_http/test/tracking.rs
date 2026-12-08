use super::*;
use ai_usage_core::{
    DerivedCacheMiss, PromptCacheDiagnosis, PromptCacheOutcome, ProviderCacheMiss, ServiceTier,
};
use {ai_usage_core::TrackedInvocation, ai_usage_core::UsageTracking};

#[derive(Default)]
struct Observations {
    begins: Mutex<Vec<TrackedInvocation>>,
    finals: Mutex<Vec<FinalizeInvocation>>,
    diagnostics: Mutex<Vec<CallDiagnostics>>,
    fail: bool,
    lose_ack: bool,
}

impl UsageTracking for Observations {
    fn begin(&self, request: TrackedInvocation) -> FinancialFuture<'_, WriteDisposition> {
        Box::pin(async move {
            let mut begins = self.begins.lock().unwrap();
            if !begins
                .iter()
                .any(|r| r.invocation_id == request.invocation_id)
            {
                begins.push(request);
            }
            if self.fail {
                return Err(FinancialError::CapabilityUnavailable);
            }
            Ok(WriteDisposition::Inserted)
        })
    }

    fn finalize(
        &self,
        evidence: FinalizeInvocation,
        diagnostics: CallDiagnostics,
    ) -> FinancialFuture<'_, WriteDisposition> {
        Box::pin(async move {
            self.diagnostics.lock().unwrap().push(diagnostics);
            let mut finals = self.finals.lock().unwrap();
            finals.push(evidence);
            if self.lose_ack && finals.len() == 1 {
                return Err(FinancialError::CapabilityUnavailable);
            }
            Ok(WriteDisposition::Inserted)
        })
    }
}

fn usage(user: &str, feature: AiFeature) -> UsageContext {
    UsageContext::new(feature, user.to_owned().try_into().unwrap())
}

#[tokio::test]
async fn no_funding_or_rates_are_required_and_request_budgets_are_unchanged() {
    let journal = Arc::new(Observations::default());
    // No financial capability, funding authorization or provider support profile.
    let context = MeteringContext::tracking_only(
        journal.clone(),
        usage("macro|opted-out@example.com", AiFeature::Chat),
    );
    let transport = Transport::new(anthropic_response());
    let client = MeteredHttpClient::new(transport.clone(), "anthropic", WireProtocol::Anthropic);
    let body = json!({"model":"model", "max_tokens":50, "tools":[{"type":"web_search"}],
        "messages":[{"content":[{"type":"image","source":{}}]}]});
    context
        .scope(async {
            for _ in 0..2 {
                let request = Request::builder()
                    .uri("https://example.test/messages")
                    .body(Bytes::from(serde_json::to_vec(&body).unwrap()))
                    .unwrap();
                client
                    .send::<_, Bytes>(request)
                    .await
                    .unwrap()
                    .into_body()
                    .await
                    .unwrap();
            }
        })
        .await;
    assert_eq!(*transport.bodies.lock().unwrap(), vec![body.clone(), body]);
    let begins = journal.begins.lock().unwrap();
    assert_eq!(begins.len(), 2);
    assert_ne!(begins[0].invocation_id, begins[1].invocation_id);
    assert_eq!(begins[0].run_id, begins[1].run_id);
    let finals = journal.finals.lock().unwrap();
    assert_eq!(finals.len(), 2);
    assert_eq!(
        finals[0].usage,
        UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(10, 5, 2, 3, 0))
    );
}

#[tokio::test]
async fn concurrent_users_and_excluded_features_keep_immutable_attribution() {
    let journal = Arc::new(Observations::default());
    let client = MeteredHttpClient::new(
        Transport::new(anthropic_response()),
        "anthropic",
        WireProtocol::Anthropic,
    );
    let a = MeteringContext::tracking_only(
        journal.clone(),
        usage("macro|a@example.com", AiFeature::ChatRename),
    );
    let b = MeteringContext::tracking_only(
        journal.clone(),
        usage("macro|b@example.com", AiFeature::Import),
    );
    let (a, b) = tokio::join!(
        a.scope(client.send::<_, Bytes>(request())),
        b.scope(client.send::<_, Bytes>(request())),
    );
    a.unwrap();
    b.unwrap();
    let begins = journal.begins.lock().unwrap();
    assert_eq!(begins.len(), 2);
    assert!(begins.iter().any(|r| r.user.as_ref() == "macro|a@example.com" && r.feature == AiFeature::ChatRename));
    assert!(
        begins
            .iter()
            .any(|r| r.user.as_ref() == "macro|b@example.com" && r.feature == AiFeature::Import)
    );
    assert_ne!(begins[0].run_id, begins[1].run_id);
}

#[tokio::test]
async fn recorder_failure_never_becomes_denial_or_stops_later_attempts() {
    let journal = Arc::new(Observations {
        fail: true,
        ..Default::default()
    });
    let context = MeteringContext::tracking_only(
        journal.clone(),
        usage("macro|exhausted@example.com", AiFeature::Chat),
    );
    let transport = Transport::new(anthropic_response());
    let client = MeteredHttpClient::new(transport.clone(), "anthropic", WireProtocol::Anthropic);
    context
        .scope(async {
            for _ in 0..2 {
                let response = client.send::<_, Bytes>(request()).await.unwrap();
                assert_eq!(response.into_body().await.unwrap(), anthropic_response());
            }
        })
        .await;
    assert_eq!(transport.calls.load(Ordering::SeqCst), 2);
    assert!(journal.finals.lock().unwrap().is_empty());
}

#[tokio::test]
async fn lost_ack_retries_identical_evidence_not_the_provider() {
    let journal = Arc::new(Observations {
        lose_ack: true,
        ..Default::default()
    });
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let transport = Transport::new(anthropic_response());
    let client = MeteredHttpClient::new(transport.clone(), "anthropic", WireProtocol::Anthropic);
    context
        .scope(client.send::<_, Bytes>(request()))
        .await
        .unwrap();
    assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
    let finals = journal.finals.lock().unwrap();
    assert_eq!(finals.len(), 2);
    assert_eq!(finals[0], finals[1]);
}

#[tokio::test]
async fn interrupted_stream_is_unresolved_without_adding_a_provider_error() {
    let journal = Arc::new(Observations::default());
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let client = MeteredHttpClient::new(
        Transport::new("data: {\"type\":\"message_start\",\"message\":{}}\n\n"),
        "anthropic",
        WireProtocol::Anthropic,
    );
    context
        .scope(async {
            let response = client.send_streaming(request()).await.unwrap();
            let chunks: Vec<_> = response.into_body().collect().await;
            assert!(chunks.iter().all(Result::is_ok));
        })
        .await;
    assert_eq!(
        journal.finals.lock().unwrap()[0].usage,
        UsageEvidence::Missing(UnresolvedReason::Interrupted)
    );
}

#[tokio::test(start_paused = true)]
async fn caller_cancellation_does_not_cancel_evidence_delivery() {
    let journal = Arc::new(Observations::default());
    let context = MeteringContext::tracking_only(
        journal.clone(),
        UsageContext::system(AiFeature::ChannelBot),
    );
    let transport = Transport {
        stall: true,
        ..Transport::new(anthropic_response())
    };
    let client = MeteredHttpClient::new(transport.clone(), "anthropic", WireProtocol::Anthropic);
    let caller =
        tokio::spawn(async move { context.scope(client.send::<_, Bytes>(request())).await });
    while transport.calls.load(Ordering::SeqCst) == 0 {
        tokio::task::yield_now().await;
    }
    caller.abort();
    let _ = caller.await;
    tokio::task::yield_now().await;
    tokio::time::advance(DRAIN_TIMEOUT + Duration::from_secs(1)).await;
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        journal.finals.lock().unwrap()[0].usage,
        UsageEvidence::Missing(UnresolvedReason::Interrupted)
    );
}

#[tokio::test]
async fn captured_financial_session_cannot_be_downgraded_by_an_observational_recorder() {
    use rig_core::test_utils::{MockCompletionModel, MockTurn};
    let recorder = ai_usage_core::with_tracking(
        Arc::new(ai_usage_core::NoOpUsageRecorder),
        Arc::new(Observations::default()),
    );
    let session_usage = UsageContext::system(AiFeature::Chat);
    let strict = MeteringContext::new(
        FinancialMode::Activated,
        FinancialCapability::Unavailable,
        session_usage.clone(),
        vec![],
    );
    let agent = crate::AgentLoop::new(recorder);
    let mut session = strict
        .scope(agent.test_session(
            Arc::new(ai_toolset::AsyncToolCollection::<()>::new()),
            Arc::new(()),
            "system",
            session_usage,
            MockCompletionModel::new([MockTurn::text("must not execute")]),
        ))
        .await;
    let caller_usage = usage("macro|other@example.com", AiFeature::Automation);
    for caller in [
        MeteringContext::tracking_only(Arc::new(Observations::default()), caller_usage.clone()),
        MeteringContext::new(
            FinancialMode::Legacy,
            FinancialCapability::Unavailable,
            caller_usage,
            vec![],
        ),
    ] {
        let error = caller
            .scope(session.send_message(vec![rig_core::message::Message::user("hello")]))
            .await
            .err()
            .expect("captured strict scope must fail closed inside a non-financial scope");
        assert!(error.to_string().contains("capability"));
    }
}

#[tokio::test]
async fn legacy_scope_does_not_disable_injected_observation_and_children_can_inherit_it() {
    let journal = Arc::new(Observations::default());
    let recorder =
        ai_usage_core::with_tracking(Arc::new(ai_usage_core::NoOpUsageRecorder), journal.clone());
    let parent_usage = usage("macro|a@example.com", AiFeature::Chat);
    let child_usage = usage("macro|b@example.com", AiFeature::ChatRename);
    let legacy = MeteringContext::new(
        FinancialMode::Legacy,
        FinancialCapability::Unavailable,
        parent_usage.clone(),
        vec![],
    );
    legacy
        .scope(async {
            let parent = MeteringContext::for_operation(recorder.as_ref(), &parent_usage).unwrap();
            parent
                .scope(async {
                    let child = MeteringContext::for_operation(
                        &ai_usage_core::NoOpUsageRecorder,
                        &child_usage,
                    )
                    .unwrap();
                    child
                        .scope(async {
                            let client = MeteredHttpClient::new(
                                Transport::new(anthropic_response()),
                                "anthropic",
                                WireProtocol::Anthropic,
                            );
                            client.send::<_, Bytes>(request()).await.unwrap();
                        })
                        .await;
                })
                .await;
        })
        .await;
    assert_eq!(journal.begins.lock().unwrap()[0].user, child_usage.user);
    assert_eq!(
        journal.begins.lock().unwrap()[0].feature,
        AiFeature::ChatRename
    );
}

#[tokio::test]
async fn scope_bridge_preserves_financial_mode_and_rebinds_observational_children() {
    let journal = Arc::new(Observations::default());
    let recorder =
        ai_usage_core::with_tracking(Arc::new(ai_usage_core::NoOpUsageRecorder), journal.clone());
    let parent_usage = usage("macro|a@example.com", AiFeature::Automation);
    let child_usage = usage("macro|b@example.com", AiFeature::Import);
    let parent = MeteringContext::for_operation(recorder.as_ref(), &parent_usage).unwrap();
    let client = MeteredHttpClient::new(
        Transport::new(anthropic_response()),
        "anthropic",
        WireProtocol::Anthropic,
    );
    parent
        .scope(async {
            let child = MeteringContext::for_operation(recorder.as_ref(), &child_usage).unwrap();
            let captured = Some(child);
            tokio::spawn(MeteringContext::carry(captured, async move {
                client.send::<_, Bytes>(request()).await
            }))
            .await
            .unwrap()
            .unwrap();
        })
        .await;
    assert_eq!(journal.begins.lock().unwrap()[0].user, child_usage.user);
    let strict = MeteringContext::new(
        FinancialMode::Activated,
        FinancialCapability::Unavailable,
        parent_usage,
        vec![],
    );
    strict
        .scope(async {
            assert!(
                MeteringContext::for_operation(recorder.as_ref(), &child_usage)
                    .unwrap()
                    .activated()
            );
            assert!(MeteringContext::require_usage(&child_usage).is_err());
        })
        .await;
}

fn tracked_send(
    journal: &Arc<Observations>,
    client: &MeteredHttpClient<Transport>,
    uri: &'static str,
    bodies: Vec<Value>,
) -> impl Future<Output = ()> {
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let client = client.clone();
    async move {
        context
            .scope(async {
                for body in bodies {
                    let request = Request::builder()
                        .uri(uri)
                        .body(Bytes::from(serde_json::to_vec(&body).unwrap()))
                        .unwrap();
                    client
                        .send::<_, Bytes>(request)
                        .await
                        .unwrap()
                        .into_body()
                        .await
                        .unwrap();
                }
            })
            .await;
    }
}

#[tokio::test]
async fn anthropic_calls_ask_for_a_diagnosis_against_the_previous_message_of_the_run() {
    let journal = Arc::new(Observations::default());
    let transport = Transport::new(Bytes::new());
    transport.remaining.lock().unwrap().extend([
        Bytes::from_static(
            br#"{"id":"msg_1","usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":0,"cache_creation_input_tokens":3000,"service_tier":"standard","speed":"standard"},"diagnostics":null}"#,
        ),
        Bytes::from_static(
            br#"{"id":"msg_2","usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":0,"cache_creation_input_tokens":3100,"speed":"standard"},"diagnostics":{"cache_miss_reason":{"type":"system_changed","cache_missed_input_tokens":3000}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"msg_3","usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":0,"cache_creation_input_tokens":3100,"speed":"standard"},"diagnostics":null}"#,
        ),
    ]);
    let client = MeteredHttpClient::new(transport.clone(), "anthropic", WireProtocol::Anthropic);
    let first = json!({"model":"claude-opus-4-8","max_tokens":50,"system":"v1",
        "messages":[{"role":"user","content":[{"type":"text","text":"hi","cache_control":{"type":"ephemeral"}}]}]});
    let second = json!({"model":"claude-opus-4-8","max_tokens":50,"system":"v2",
        "messages":[{"role":"user","content":[{"type":"text","text":"hi"}]},
            {"role":"assistant","content":"hello"},
            {"role":"user","content":[{"type":"text","text":"more","cache_control":{"type":"ephemeral"}}]}]});
    let other_model = json!({"model":"claude-sonnet-4-6","max_tokens":50,"system":"v2",
        "messages":[{"role":"user","content":[{"type":"text","text":"hi"}]}]});
    tracked_send(
        &journal,
        &client,
        "https://api.anthropic.com/v1/messages",
        vec![first, second, other_model],
    )
    .await;

    let bodies = transport.bodies.lock().unwrap();
    assert_eq!(
        bodies[0]["diagnostics"],
        json!({"previous_message_id": null})
    );
    assert_eq!(
        bodies[1]["diagnostics"],
        json!({"previous_message_id": "msg_1"})
    );
    // Another model: opt in without naming the other model's message.
    assert_eq!(
        bodies[2]["diagnostics"],
        json!({"previous_message_id": null})
    );
    assert_eq!(
        *journal.diagnostics.lock().unwrap(),
        vec![
            CallDiagnostics {
                service_tier: Some(ServiceTier::Standard),
                prompt_cache: Some(PromptCacheDiagnosis {
                    outcome: PromptCacheOutcome::Miss,
                    provider_reason: None,
                    derived_reason: Some(DerivedCacheMiss::FirstCall),
                    changed_section: None,
                }),
            },
            CallDiagnostics {
                service_tier: Some(ServiceTier::Standard),
                prompt_cache: Some(PromptCacheDiagnosis {
                    outcome: PromptCacheOutcome::Miss,
                    provider_reason: Some(ProviderCacheMiss::SystemChanged),
                    derived_reason: Some(DerivedCacheMiss::SystemChanged),
                    changed_section: None,
                }),
            },
            CallDiagnostics {
                service_tier: Some(ServiceTier::Standard),
                prompt_cache: Some(PromptCacheDiagnosis {
                    outcome: PromptCacheOutcome::Miss,
                    provider_reason: None,
                    derived_reason: Some(DerivedCacheMiss::ModelChanged),
                    changed_section: None,
                }),
            },
        ]
    );
}

#[tokio::test]
async fn diagnosis_fields_go_only_to_the_providers_own_hosts() {
    for (provider, protocol, uri) in [
        // A proxy or emulator speaking the same wire protocol.
        (
            "anthropic",
            WireProtocol::Anthropic,
            "https://proxy.example.test/v1/messages",
        ),
        (
            "openai",
            WireProtocol::Responses,
            "https://proxy.example.test/v1/responses",
        ),
        // Another provider behind the same protocol, on an official-looking host.
        (
            "fireworks",
            WireProtocol::Anthropic,
            "https://api.anthropic.com/v1/messages",
        ),
        (
            "fireworks",
            WireProtocol::Responses,
            "https://api.openai.com/v1/responses",
        ),
        // Chat Completions on OpenAI's host does not accept Responses' field.
        (
            "openai",
            WireProtocol::ChatCompletions,
            "https://api.openai.com/v1/chat/completions",
        ),
    ] {
        let journal = Arc::new(Observations::default());
        let transport = Transport::new(Bytes::from_static(
            br#"{"id":"resp_1","usage":{"input_tokens":10,"output_tokens":5,"prompt_tokens":10,"completion_tokens":5}}"#,
        ));
        let client = MeteredHttpClient::new(transport.clone(), provider, protocol);
        let body = json!({"model":"model","max_tokens":50,"input":[]});
        tracked_send(&journal, &client, uri, vec![body.clone(), body.clone()]).await;
        assert_eq!(
            *transport.bodies.lock().unwrap(),
            vec![body.clone(), body],
            "{provider} at {uri}"
        );
    }
}

#[tokio::test]
async fn openai_compares_with_the_previous_response_of_the_same_model_only() {
    let journal = Arc::new(Observations::default());
    let transport = Transport::new(Bytes::new());
    transport.remaining.lock().unwrap().extend([
        Bytes::from_static(
            br#"{"id":"resp_1","service_tier":"default","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"resp_2","service_tier":"priority","prompt_cache_diagnostics":{"type":"cache_miss","reason":"tools_changed","cache_missed_tokens":1900},"usage":{"input_tokens":2100,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"resp_3","usage":{"input_tokens":2200,"output_tokens":5,"input_tokens_details":{"cached_tokens":2048}}}"#,
        ),
    ]);
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let input = json!([{"role":"system","content":"be brief"},{"role":"user","content":"hi"}]);
    tracked_send(
        &journal,
        &client,
        "https://api.openai.com/v1/responses",
        vec![
            json!({"model":"gpt-6-astra","max_output_tokens":50,"input":input,"tools":[]}),
            json!({"model":"gpt-6-astra","max_output_tokens":50,"input":input,
                "tools":[{"type":"function","name":"search"}]}),
            json!({"model":"gpt-6-luna","max_output_tokens":50,"input":input,
                "tools":[{"type":"function","name":"search"}]}),
        ],
    )
    .await;

    let bodies = transport.bodies.lock().unwrap();
    assert_eq!(bodies[0].get("prompt_cache_options"), None);
    assert_eq!(
        bodies[1]["prompt_cache_options"],
        json!({"comparison_response_id": "resp_1"})
    );
    // Another model: no comparison with the other model's response.
    assert_eq!(bodies[2].get("prompt_cache_options"), None);
    let diagnostics = journal.diagnostics.lock().unwrap();
    assert_eq!(
        diagnostics[1],
        CallDiagnostics {
            service_tier: Some(ServiceTier::Priority),
            prompt_cache: Some(PromptCacheDiagnosis {
                outcome: PromptCacheOutcome::Miss,
                provider_reason: Some(ProviderCacheMiss::ToolsChanged),
                derived_reason: Some(DerivedCacheMiss::ToolsChanged),
                changed_section: None,
            }),
        }
    );
    assert_eq!(
        diagnostics[2].prompt_cache,
        Some(PromptCacheDiagnosis {
            outcome: PromptCacheOutcome::Hit,
            provider_reason: None,
            derived_reason: None,
            changed_section: None,
        })
    );
}

#[tokio::test]
async fn providers_without_a_diagnosis_get_the_derived_reason_alone() {
    for (protocol, uri, first, second, response) in [
        (
            WireProtocol::Gemini,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-4:generateContent",
            json!({"contents":[{"role":"user","parts":[{"text":"a"}]}]}),
            // An edited earlier turn.
            json!({"contents":[{"role":"user","parts":[{"text":"b"}]},
                {"role":"model","parts":[{"text":"c"}]}]}),
            Bytes::from_static(
                br#"{"responseId":"r","candidates":[{"finishReason":"STOP"}],"usageMetadata":{"promptTokenCount":3000,"candidatesTokenCount":5,"totalTokenCount":3005}}"#,
            ),
        ),
        (
            WireProtocol::ChatCompletions,
            "https://api.fireworks.ai/inference/v1/chat/completions",
            json!({"model":"m","max_tokens":5,"messages":[{"role":"user","content":"a"}]}),
            json!({"model":"m","max_tokens":5,"messages":[{"role":"user","content":"b"},
                {"role":"assistant","content":"c"}]}),
            Bytes::from_static(
                br#"{"id":"c","choices":[{"finish_reason":"stop"}],"usage":{"prompt_tokens":3000,"completion_tokens":5,"total_tokens":3005}}"#,
            ),
        ),
    ] {
        let journal = Arc::new(Observations::default());
        let transport = Transport::new(response);
        let client = MeteredHttpClient::new(transport.clone(), "provider", protocol);
        tracked_send(&journal, &client, uri, vec![first.clone(), second.clone()]).await;
        assert_eq!(*transport.bodies.lock().unwrap(), vec![first, second]);
        let diagnostics = journal.diagnostics.lock().unwrap();
        assert_eq!(
            diagnostics[1].prompt_cache,
            Some(PromptCacheDiagnosis {
                outcome: PromptCacheOutcome::Miss,
                provider_reason: None,
                derived_reason: Some(DerivedCacheMiss::HistoryChanged),
                changed_section: None,
            }),
            "{protocol:?}"
        );
    }
}
