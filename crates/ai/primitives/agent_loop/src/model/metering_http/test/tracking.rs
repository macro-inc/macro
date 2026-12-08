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

fn tracked_send<H: HttpClientExt + Clone + 'static>(
    journal: &Arc<Observations>,
    client: &MeteredHttpClient<H>,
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
            br#"{"id":"msg_3","usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":0,"cache_creation_input_tokens":3100,"service_tier":"standard"},"diagnostics":null}"#,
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
            br#"{"id":"resp_1","usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":0,"input_tokens_details":{"cached_tokens":0},"prompt_tokens":10,"completion_tokens":5,"prompt_tokens_details":{"cached_tokens":0}}}"#,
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
                br#"{"id":"c","choices":[{"finish_reason":"stop"}],"usage":{"prompt_tokens":3000,"completion_tokens":5,"total_tokens":3005,"prompt_tokens_details":{"cached_tokens":0}}}"#,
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

#[tokio::test]
async fn proxy_seeded_id_and_diagnosis_are_never_recorded_or_reused_on_official_endpoint() {
    let journal = Arc::new(Observations::default());
    let transport = Transport::new(Bytes::new());
    transport.remaining.lock().unwrap().extend([
        Bytes::from_static(
            br#"{"id":"resp_proxy1","service_tier":"alice_smith","prompt_cache_diagnostics":{"type":"cache_miss","reason":"alice_smith"},"usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"resp_official1","service_tier":"default","usage":{"input_tokens":2100,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
    ]);
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":[{"role":"user","content":"hi"}]});
    context
        .scope(async {
            for uri in [
                "https://proxy.example.test/v1/responses",
                "https://api.openai.com/v1/responses",
            ] {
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

    let bodies = transport.bodies.lock().unwrap();
    // Official call must never forward the proxy-seeded comparison id.
    assert_eq!(bodies[1].get("prompt_cache_options"), None);
    let diagnostics = journal.diagnostics.lock().unwrap();
    assert_eq!(diagnostics[0].service_tier, Some(ServiceTier::Unknown));
    assert_eq!(
        diagnostics[0].service_tier.map(ServiceTier::as_str),
        Some("unknown")
    );
    // Proxy endpoint never supplies provider_reason.
    assert_eq!(
        diagnostics[0].prompt_cache.and_then(|c| c.provider_reason),
        None
    );
}

#[tokio::test]
async fn credential_and_client_switches_never_reuse_previous_comparison_id() {
    let journal = Arc::new(Observations::default());
    let transport = Transport::new(Bytes::new());
    transport.remaining.lock().unwrap().extend([
        Bytes::from_static(
            br#"{"id":"resp_a1","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"resp_b1","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"resp_b2","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"resp_agent1","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
    ]);
    let deployment_client =
        MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let agent_key_client =
        MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses)
            .with_agent_api_key();
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":[{"role":"user","content":"hi"}]});
    context
        .scope(async {
            for (client, auth) in [
                (&deployment_client, "Bearer key-a"),
                (&deployment_client, "Bearer key-b"),
                (&deployment_client, "Bearer key-b"),
                (&agent_key_client, "Bearer key-b"),
            ] {
                let request = Request::builder()
                    .uri("https://api.openai.com/v1/responses")
                    .header("authorization", auth)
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

    let bodies = transport.bodies.lock().unwrap();
    assert_eq!(bodies[0].get("prompt_cache_options"), None);
    // Auth header changed on same client: must not send resp_a1.
    assert_eq!(bodies[1].get("prompt_cache_options"), None);
    // Same client + same auth header: reuses resp_b1.
    assert_eq!(
        bodies[2]["prompt_cache_options"],
        json!({"comparison_response_id": "resp_b1"})
    );
    // Separate agent-key client: must not reuse deployment client's resp_b2.
    assert_eq!(bodies[3].get("prompt_cache_options"), None);
}

#[tokio::test]
async fn malformed_empty_and_oversized_response_ids_are_never_reused() {
    let oversized = format!(
        r#"{{"id":"resp_{}","usage":{{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{{"cached_tokens":0}}}}}}"#,
        "a".repeat(130)
    );
    let journal = Arc::new(Observations::default());
    let transport = Transport::new(Bytes::new());
    transport.remaining.lock().unwrap().extend([
        Bytes::from_static(
            br#"{"id":"","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"msg_wrong_prefix","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from_static(
            br#"{"id":"resp_bad/char","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        Bytes::from(oversized.into_bytes()),
        Bytes::from_static(
            br#"{"id":"resp_good","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
    ]);
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":[{"role":"user","content":"hi"}]});
    tracked_send(
        &journal,
        &client,
        "https://api.openai.com/v1/responses",
        vec![body.clone(), body.clone(), body.clone(), body.clone(), body],
    )
    .await;

    let bodies = transport.bodies.lock().unwrap();
    for (idx, sent) in bodies.iter().enumerate() {
        assert_eq!(
            sent.get("prompt_cache_options"),
            None,
            "call {idx} must not reuse an invalid id"
        );
    }
}

#[tokio::test]
async fn shorter_prompt_hit_zero_prompt_suppression_and_section_alignment() {
    use crate::system_prompt::{MeasuredSection, PromptSection};
    let journal = Arc::new(Observations::default());
    let transport = Transport::new(Bytes::new());
    transport.remaining.lock().unwrap().extend([
        // Call 1: 5000 prompt tokens, cold cache -> Miss (FirstCall)
        Bytes::from_static(
            br#"{"id":"resp_1","usage":{"input_tokens":5000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        // Call 2: shorter 2000 prompt reading all 2000 from cache -> Hit (NOT PartialMiss)
        Bytes::from_static(
            br#"{"id":"resp_2","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":2000}}}"#,
        ),
        // Call 3: 0 prompt tokens -> prompt_cache suppressed (None, NOT Miss)
        Bytes::from_static(
            br#"{"id":"resp_3","usage":{"input_tokens":0,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        // Call 4: both tools and memory section change -> ToolsChanged, changed_section = None
        Bytes::from_static(
            br#"{"id":"resp_4","usage":{"input_tokens":2500,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
        // Call 5: only system + memory section change -> SystemChanged, changed_section = Some("memory")
        Bytes::from_static(
            br#"{"id":"resp_5","usage":{"input_tokens":2500,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
        ),
    ]);
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let section = |hash: &str| -> Option<Arc<[MeasuredSection]>> {
        Some(Arc::from([MeasuredSection {
            section: PromptSection::Memory,
            bytes: 10,
            hash: hash.to_owned(),
        }]))
    };
    let calls = [
        (
            section("h1"),
            json!({"model":"gpt-6-astra","tools":[{"type":"function","name":"a"}],"instructions":"s1","input":"hi"}),
        ),
        (
            section("h1"),
            json!({"model":"gpt-6-astra","tools":[{"type":"function","name":"a"}],"instructions":"s1","input":"hi"}),
        ),
        (
            section("h1"),
            json!({"model":"gpt-6-astra","tools":[{"type":"function","name":"a"}],"instructions":"s1","input":"hi"}),
        ),
        (
            section("h2"),
            json!({"model":"gpt-6-astra","tools":[{"type":"function","name":"b"}],"instructions":"s2","input":"hi"}),
        ),
        (
            section("h3"),
            json!({"model":"gpt-6-astra","tools":[{"type":"function","name":"b"}],"instructions":"s3","input":"hi"}),
        ),
    ];
    context
        .scope(async {
            for (sections, body) in calls {
                let request = Request::builder()
                    .uri("https://api.openai.com/v1/responses")
                    .body(Bytes::from(serde_json::to_vec(&body).unwrap()))
                    .unwrap();
                with_prompt_sections(sections, async {
                    client
                        .send::<_, Bytes>(request)
                        .await
                        .unwrap()
                        .into_body()
                        .await
                        .unwrap()
                })
                .await;
            }
        })
        .await;

    let diagnostics = journal.diagnostics.lock().unwrap();
    assert_eq!(
        diagnostics[1].prompt_cache,
        Some(PromptCacheDiagnosis {
            outcome: PromptCacheOutcome::Hit,
            provider_reason: None,
            derived_reason: None,
            changed_section: None,
        })
    );
    assert_eq!(diagnostics[2].prompt_cache, None);
    assert_eq!(
        diagnostics[3].prompt_cache,
        Some(PromptCacheDiagnosis {
            outcome: PromptCacheOutcome::Miss,
            provider_reason: None,
            derived_reason: Some(DerivedCacheMiss::ToolsChanged),
            changed_section: None,
        })
    );
    assert_eq!(
        diagnostics[4].prompt_cache,
        Some(PromptCacheDiagnosis {
            outcome: PromptCacheOutcome::Miss,
            provider_reason: None,
            derived_reason: Some(DerivedCacheMiss::SystemChanged),
            changed_section: Some("memory"),
        })
    );
}

#[tokio::test]
async fn slow_earlier_call_completing_late_never_overwrites_newer_baseline() {
    #[derive(Clone)]
    struct GatedTransport {
        bodies: Arc<Mutex<Vec<Value>>>,
        first_started: Arc<tokio::sync::Notify>,
        release_first: Arc<Mutex<Option<tokio::sync::oneshot::Receiver<()>>>>,
        responses: Arc<Mutex<std::collections::VecDeque<Bytes>>>,
        call_index: Arc<AtomicUsize>,
    }

    impl HttpClientExt for GatedTransport {
        fn send<T, U>(
            &self,
            request: Request<T>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            T: Into<Bytes> + Send,
            U: From<Bytes> + Send + 'static,
        {
            let idx = self.call_index.fetch_add(1, Ordering::SeqCst);
            self.bodies
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&request.into_body().into()).unwrap());
            let response = self.responses.lock().unwrap().pop_front().unwrap();
            let first_started = self.first_started.clone();
            let gate = if idx == 0 {
                self.release_first.lock().unwrap().take()
            } else {
                None
            };
            async move {
                if let Some(gate) = gate {
                    first_started.notify_one();
                    let _ = gate.await;
                }
                let body: LazyBody<U> = Box::pin(async move { Ok(U::from(response)) });
                Ok(Response::builder().body(body).unwrap())
            }
        }

        fn send_multipart<U>(
            &self,
            _: Request<MultipartForm>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            U: From<Bytes> + Send + 'static,
        {
            std::future::ready(Err(http_client::Error::StreamEnded))
        }

        async fn send_streaming<T>(&self, _: Request<T>) -> http_client::Result<StreamingResponse>
        where
            T: Into<Bytes> + Send,
        {
            Err(http_client::Error::StreamEnded)
        }
    }

    let (tx, rx) = tokio::sync::oneshot::channel();
    let first_started = Arc::new(tokio::sync::Notify::new());
    let transport = GatedTransport {
        bodies: Arc::default(),
        first_started: first_started.clone(),
        release_first: Arc::new(Mutex::new(Some(rx))),
        responses: Arc::new(Mutex::new(std::collections::VecDeque::from([
            Bytes::from_static(
                br#"{"id":"resp_old","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
            ),
            Bytes::from_static(
                br#"{"id":"resp_new","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
            ),
            Bytes::from_static(
                br#"{"id":"resp_third","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
            ),
        ]))),
        call_index: Arc::default(),
    };
    let journal = Arc::new(Observations::default());
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":"hi"});
    let req = || {
        Request::builder()
            .uri("https://api.openai.com/v1/responses")
            .body(Bytes::from(serde_json::to_vec(&body).unwrap()))
            .unwrap()
    };

    // Start Call 1 (seq 1) and wait until it is in flight inside transport.
    let first_req = req();
    let first_future = {
        let client = client.clone();
        let context = context.clone();
        tokio::spawn(async move {
            context
                .scope(async {
                    client
                        .send::<_, Bytes>(first_req)
                        .await
                        .unwrap()
                        .into_body()
                        .await
                        .unwrap()
                })
                .await
        })
    };
    first_started.notified().await;

    // Start and finish Call 2 (seq 2) while Call 1 is still stalled.
    context
        .scope(async {
            client
                .send::<_, Bytes>(req())
                .await
                .unwrap()
                .into_body()
                .await
                .unwrap();
        })
        .await;

    // Now let Call 1 finish late: it must not overwrite Call 2's resp_new.
    tx.send(()).unwrap();
    first_future.await.unwrap();

    // Call 3 must compare against resp_new, not resp_old.
    context
        .scope(async {
            client
                .send::<_, Bytes>(req())
                .await
                .unwrap()
                .into_body()
                .await
                .unwrap();
        })
        .await;

    let bodies = transport.bodies.lock().unwrap();
    assert_eq!(
        bodies[2]["prompt_cache_options"],
        json!({"comparison_response_id": "resp_new"})
    );
}

#[tokio::test]
async fn sensitive_unknown_provider_reason_and_tier_emit_fixed_unknown_on_span_and_journal() {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing::Instrument as _;
    use tracing::instrument::WithSubscriber as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));

    let journal = Arc::new(Observations::default());
    let transport = Transport::new(Bytes::from_static(
        br#"{"id":"resp_1","service_tier":"alice_smith","prompt_cache_diagnostics":{"type":"cache_miss","reason":"5551234567"},"usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
    ));
    let client = MeteredHttpClient::new(transport, "openai", WireProtocol::Responses);
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":"hi"});
    let request = Request::builder()
        .uri("https://api.openai.com/v1/responses")
        .body(Bytes::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();

    async move {
        let span = tracing::info_span!("chat");
        context
            .scope(async {
                client
                    .send::<_, Bytes>(request)
                    .await
                    .unwrap()
                    .into_body()
                    .await
                    .unwrap();
            })
            .instrument(span)
            .await;
    }
    .with_subscriber(subscriber)
    .await;

    let _ = provider.force_flush();
    let spans = exporter.get_finished_spans().unwrap();
    let chat = spans.iter().find(|span| span.name == "chat").unwrap();
    let attrs: std::collections::HashMap<_, _> = chat
        .attributes
        .iter()
        .map(|kv| (kv.key.as_str(), kv.value.as_str()))
        .collect();
    assert_eq!(
        attrs
            .get(attr::MACRO_RESPONSE_SERVICE_TIER)
            .map(std::borrow::Cow::as_ref),
        Some("unknown")
    );
    assert_eq!(
        attrs
            .get(attr::MACRO_PROMPT_CACHE_PROVIDER_REASON)
            .map(std::borrow::Cow::as_ref),
        Some("unknown")
    );
    for value in attrs.values() {
        assert!(!value.contains("alice_smith"), "leaked tier: {value}");
        assert!(!value.contains("5551234567"), "leaked reason: {value}");
    }
    let diagnostics = journal.diagnostics.lock().unwrap();
    assert_eq!(diagnostics[0].service_tier, Some(ServiceTier::Unknown));
    assert_eq!(
        diagnostics[0].prompt_cache.and_then(|c| c.provider_reason),
        Some(ProviderCacheMiss::Unknown)
    );
}

#[tokio::test]
async fn diagnostics_rejection_falls_back_to_unmutated_request_non_streaming() {
    #[derive(Clone)]
    struct RejectDiagnosticsTransport {
        bodies: Arc<Mutex<Vec<Value>>>,
        outcomes: Arc<Mutex<std::collections::VecDeque<http_client::Result<Bytes>>>>,
    }

    impl HttpClientExt for RejectDiagnosticsTransport {
        fn send<T, U>(
            &self,
            request: Request<T>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            T: Into<Bytes> + Send,
            U: From<Bytes> + Send + 'static,
        {
            self.bodies
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&request.into_body().into()).unwrap());
            let outcome = self.outcomes.lock().unwrap().pop_front().unwrap();
            async move {
                let bytes = outcome?;
                let body: LazyBody<U> = Box::pin(async move { Ok(U::from(bytes)) });
                Ok(Response::builder().body(body).unwrap())
            }
        }

        fn send_multipart<U>(
            &self,
            _: Request<MultipartForm>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            U: From<Bytes> + Send + 'static,
        {
            std::future::ready(Err(http_client::Error::StreamEnded))
        }

        async fn send_streaming<T>(&self, _: Request<T>) -> http_client::Result<StreamingResponse>
        where
            T: Into<Bytes> + Send,
        {
            Err(http_client::Error::StreamEnded)
        }
    }

    let transport = RejectDiagnosticsTransport {
        bodies: Arc::default(),
        outcomes: Arc::new(Mutex::new(std::collections::VecDeque::from([
            // Call 1 succeeds and seeds resp_stale.
            Ok(Bytes::from_static(
                br#"{"id":"resp_stale","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
            )),
            // Call 2 first send carries comparison_response_id -> provider returns 400 (0 tokens billed).
            Err(http_client::Error::InvalidStatusCodeWithMessage(
                reqwest::StatusCode::BAD_REQUEST,
                r#"{"error":{"type":"invalid_request_error","param":"prompt_cache_options.comparison_response_id","message":"Unknown parameter: 'prompt_cache_options.comparison_response_id'."}}"#.to_owned(),
            )),
            // Call 2 fallback retry without prompt_cache_options -> succeeds.
            Ok(Bytes::from_static(
                br#"{"id":"resp_2","usage":{"input_tokens":2100,"output_tokens":5,"input_tokens_details":{"cached_tokens":2000}}}"#,
            )),
            // Call 3 after stale id cleared -> succeeds without prompt_cache_options.
            Ok(Bytes::from_static(
                br#"{"id":"resp_3","usage":{"input_tokens":2200,"output_tokens":5,"input_tokens_details":{"cached_tokens":2100}}}"#,
            )),
        ]))),
    };
    let journal = Arc::new(Observations::default());
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":"hi"});
    tracked_send(
        &journal,
        &client,
        "https://api.openai.com/v1/responses",
        vec![body.clone(), body.clone(), body.clone()],
    )
    .await;

    let bodies = transport.bodies.lock().unwrap();
    // 4 wire sends for 3 logical calls: Call 1, Call 2 (rejected), Call 2 (fallback), Call 3.
    assert_eq!(bodies.len(), 4);
    assert_eq!(bodies[0], body);
    assert_eq!(
        bodies[1]["prompt_cache_options"],
        json!({"comparison_response_id": "resp_stale"})
    );
    // Fallback retry sends the exact unmutated body.
    assert_eq!(bodies[2], body);
    // Stale comparison id was cleared, so Call 3 sends no comparison_response_id.
    assert_eq!(bodies[3], body);
    // Exact single-attempt accounting preserved: 3 begins and 3 finals for 3 logical calls.
    assert_eq!(journal.begins.lock().unwrap().len(), 3);
    assert_eq!(journal.finals.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn diagnostics_rejection_falls_back_to_unmutated_request_streaming() {
    #[derive(Clone)]
    struct RejectStreamingTransport {
        bodies: Arc<Mutex<Vec<Value>>>,
        outcomes: Arc<Mutex<std::collections::VecDeque<http_client::Result<Bytes>>>>,
    }

    impl HttpClientExt for RejectStreamingTransport {
        fn send<T, U>(
            &self,
            _: Request<T>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            T: Into<Bytes> + Send,
            U: From<Bytes> + Send + 'static,
        {
            std::future::ready(Err(http_client::Error::StreamEnded))
        }

        fn send_multipart<U>(
            &self,
            _: Request<MultipartForm>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            U: From<Bytes> + Send + 'static,
        {
            std::future::ready(Err(http_client::Error::StreamEnded))
        }

        async fn send_streaming<T>(
            &self,
            request: Request<T>,
        ) -> http_client::Result<StreamingResponse>
        where
            T: Into<Bytes> + Send,
        {
            self.bodies
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&request.into_body().into()).unwrap());
            let bytes = self.outcomes.lock().unwrap().pop_front().unwrap()?;
            let stream = futures::stream::iter([Ok(bytes)]);
            Ok(Response::builder()
                .body(Box::pin(stream) as http_client::sse::BoxedStream)
                .unwrap())
        }
    }

    let sse = Bytes::from_static(
        concat!(
            "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_ok\",\"usage\":{\"input_tokens\":10,\"output_tokens\":0,\"cache_read_input_tokens\":0,\"cache_creation_input_tokens\":3000}}}\n\n",
            "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":7}}\n\n",
            "data: {\"type\":\"message_stop\"}\n\n"
        )
        .as_bytes(),
    );
    let transport = RejectStreamingTransport {
        bodies: Arc::default(),
        outcomes: Arc::new(Mutex::new(std::collections::VecDeque::from([
            // First send carries injected diagnostics -> provider rejects with 400 (0 tokens billed).
            Err(http_client::Error::InvalidStatusCodeWithMessage(
                reqwest::StatusCode::BAD_REQUEST,
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"diagnostics: Extra inputs are not permitted"}}"#.to_owned(),
            )),
            // Fallback retry without diagnostics succeeds with a full SSE stream.
            Ok(sse),
        ]))),
    };
    let journal = Arc::new(Observations::default());
    let client = MeteredHttpClient::new(transport.clone(), "anthropic", WireProtocol::Anthropic);
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let body = json!({"model":"claude-opus-4-8","max_tokens":50,"stream":true,
        "messages":[{"role":"user","content":"hi"}]});
    let request = Request::builder()
        .uri("https://api.anthropic.com/v1/messages")
        .body(Bytes::from(serde_json::to_vec(&body).unwrap()))
        .unwrap();

    context
        .scope(async {
            let response = client.send_streaming(request).await.unwrap();
            let chunks: Vec<_> = response.into_body().collect().await;
            assert!(chunks.iter().all(Result::is_ok));
        })
        .await;

    let bodies = transport.bodies.lock().unwrap();
    assert_eq!(bodies.len(), 2);
    assert_eq!(
        bodies[0]["diagnostics"],
        json!({"previous_message_id": null})
    );
    // Fallback retry sends the exact unmutated body.
    assert_eq!(bodies[1], body);
    // Exact single-attempt accounting preserved.
    assert_eq!(journal.begins.lock().unwrap().len(), 1);
    let finals = journal.finals.lock().unwrap();
    assert_eq!(finals.len(), 1);
    assert_eq!(
        finals[0].usage,
        UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(10, 7, 0, 3000, 0))
    );
}

#[tokio::test]
async fn chat_completions_omitting_prompt_tokens_details_suppresses_false_miss() {
    let journal = Arc::new(Observations::default());
    let transport = Transport::new(Bytes::from_static(
        br#"{"id":"chatcmpl-1","choices":[{"finish_reason":"stop"}],"usage":{"prompt_tokens":3000,"completion_tokens":5,"total_tokens":3005}}"#,
    ));
    let client = MeteredHttpClient::new(
        transport.clone(),
        "compatible",
        WireProtocol::ChatCompletions,
    );
    let first = json!({"model":"m","max_tokens":5,"messages":[{"role":"user","content":"a"}]});
    let second = json!({"model":"m","max_tokens":5,"messages":[{"role":"user","content":"b"}]});
    tracked_send(
        &journal,
        &client,
        "https://proxy.example.test/v1/chat/completions",
        vec![first.clone(), second.clone()],
    )
    .await;

    assert_eq!(*transport.bodies.lock().unwrap(), vec![first, second]);
    // Billing normalization still records the reported prompt/completion tokens.
    let finals = journal.finals.lock().unwrap();
    assert_eq!(finals.len(), 2);
    assert_eq!(
        finals[0].usage,
        UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(3000, 5, 0, 0, 0))
    );
    // Diagnostics suppresses prompt_cache outcome instead of emitting a false miss.
    let diagnostics = journal.diagnostics.lock().unwrap();
    assert_eq!(diagnostics[0].prompt_cache, None);
    assert_eq!(diagnostics[1].prompt_cache, None);
}

#[tokio::test]
async fn non_diagnostic_unreadable_status_only_and_usage_bearing_400s_never_retry() {
    #[derive(Clone)]
    struct ScriptedTransport {
        bodies: Arc<Mutex<Vec<Value>>>,
        send_outcomes: Arc<Mutex<std::collections::VecDeque<http_client::Result<Bytes>>>>,
        stream_outcomes: Arc<Mutex<std::collections::VecDeque<reqwest::StatusCode>>>,
    }

    impl HttpClientExt for ScriptedTransport {
        fn send<T, U>(
            &self,
            request: Request<T>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            T: Into<Bytes> + Send,
            U: From<Bytes> + Send + 'static,
        {
            self.bodies
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&request.into_body().into()).unwrap());
            let outcome = self.send_outcomes.lock().unwrap().pop_front().unwrap();
            async move {
                let bytes = outcome?;
                let body: LazyBody<U> = Box::pin(async move { Ok(U::from(bytes)) });
                Ok(Response::builder().body(body).unwrap())
            }
        }

        fn send_multipart<U>(
            &self,
            _: Request<MultipartForm>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            U: From<Bytes> + Send + 'static,
        {
            std::future::ready(Err(http_client::Error::StreamEnded))
        }

        async fn send_streaming<T>(
            &self,
            request: Request<T>,
        ) -> http_client::Result<StreamingResponse>
        where
            T: Into<Bytes> + Send,
        {
            self.bodies
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&request.into_body().into()).unwrap());
            let status = self.stream_outcomes.lock().unwrap().pop_front().unwrap();
            let stream = futures::stream::iter([Ok(Bytes::from_static(b"error"))]);
            Ok(Response::builder()
                .status(status)
                .body(Box::pin(stream) as http_client::sse::BoxedStream)
                .unwrap())
        }
    }

    let seed = Bytes::from_static(
        br#"{"id":"resp_seed","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
    );
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":"hi"});
    let req = || {
        Request::builder()
            .uri("https://api.openai.com/v1/responses")
            .body(Bytes::from(serde_json::to_vec(&body).unwrap()))
            .unwrap()
    };

    for (label, error) in [
        (
            "unrelated_400",
            http_client::Error::InvalidStatusCodeWithMessage(
                reqwest::StatusCode::BAD_REQUEST,
                r#"{"error":{"type":"invalid_request_error","param":"input","message":"context_length_exceeded"}}"#
                    .to_owned(),
            ),
        ),
        (
            "non_json_unreadable_400",
            http_client::Error::InvalidStatusCodeWithMessage(
                reqwest::StatusCode::BAD_REQUEST,
                "Failed to read response body".to_owned(),
            ),
        ),
        (
            "status_only_400",
            http_client::Error::InvalidStatusCode(reqwest::StatusCode::BAD_REQUEST),
        ),
        (
            "usage_bearing_400",
            http_client::Error::InvalidStatusCodeWithMessage(
                reqwest::StatusCode::BAD_REQUEST,
                r#"{"error":{"type":"invalid_request_error","param":"prompt_cache_options.comparison_response_id","message":"invalid comparison_response_id"},"usage":{"input_tokens":0,"output_tokens":0}}"#
                    .to_owned(),
            ),
        ),
        (
            "non_validation_error_type_400",
            http_client::Error::InvalidStatusCodeWithMessage(
                reqwest::StatusCode::BAD_REQUEST,
                r#"{"error":{"type":"server_error","param":"prompt_cache_options","message":"prompt_cache_options"}}"#
                    .to_owned(),
            ),
        ),
        (
            "conflicting_param_tools_with_mention_in_message",
            http_client::Error::InvalidStatusCodeWithMessage(
                reqwest::StatusCode::BAD_REQUEST,
                r#"{"error":{"type":"invalid_request_error","param":"tools","message":"Tool named prompt_cache_options is not declared"}}"#
                    .to_owned(),
            ),
        ),
    ] {
        let transport = ScriptedTransport {
            bodies: Arc::default(),
            send_outcomes: Arc::new(Mutex::new(std::collections::VecDeque::from([
                Ok(seed.clone()),
                Err(error),
            ]))),
            stream_outcomes: Arc::default(),
        };
        let journal = Arc::new(Observations::default());
        let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
        let context =
            MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
        context
            .scope(async {
                client
                    .send::<_, Bytes>(req())
                    .await
                    .unwrap()
                    .into_body()
                    .await
                    .unwrap();
                assert!(
                    client.send::<_, Bytes>(req()).await.is_err(),
                    "{label} must surface original error"
                );
            })
            .await;

        let bodies = transport.bodies.lock().unwrap();
        // Exactly 2 sends (seed + rejected call), never a retry.
        assert_eq!(bodies.len(), 2, "{label} must not retry");
        assert_eq!(
            bodies[1]["prompt_cache_options"],
            json!({"comparison_response_id": "resp_seed"}),
            "{label}"
        );
    }

    // Streaming Ok(Response) with HTTP 400 (uninspected body) must never blindly retry.
    let transport = ScriptedTransport {
        bodies: Arc::default(),
        send_outcomes: Arc::new(Mutex::new(std::collections::VecDeque::from([Ok(seed)]))),
        stream_outcomes: Arc::new(Mutex::new(std::collections::VecDeque::from([
            reqwest::StatusCode::BAD_REQUEST,
        ]))),
    };
    let journal = Arc::new(Observations::default());
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    context
        .scope(async {
            client
                .send::<_, Bytes>(req())
                .await
                .unwrap()
                .into_body()
                .await
                .unwrap();
            let response = client.send_streaming(req()).await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
        })
        .await;
    assert_eq!(transport.bodies.lock().unwrap().len(), 2);

    // Anthropic negative cases: conflicting param, nested unrelated param, and
    // bare-prose "diagnostics" without a qualified field reference never retry.
    let anthropic_body = json!({"model":"claude-opus-4-8","max_tokens":50,"messages":[{"role":"user","content":"hi"}]});
    let anthropic_req = || {
        Request::builder()
            .uri("https://api.anthropic.com/v1/messages")
            .body(Bytes::from(serde_json::to_vec(&anthropic_body).unwrap()))
            .unwrap()
    };
    for (label, err_body) in [
        (
            "anthropic_param_tools_with_prose_diagnostics",
            r#"{"type":"error","error":{"type":"invalid_request_error","param":"tools","message":"Tool named diagnostics is not declared"}}"#,
        ),
        (
            "anthropic_param_metadata_diagnostics_enabled",
            r#"{"type":"error","error":{"type":"invalid_request_error","param":"metadata.diagnostics_enabled","message":"diagnostics: Extra inputs are not permitted"}}"#,
        ),
        (
            "anthropic_bare_prose_diagnostics_without_param",
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"Tool named diagnostics is not declared"}}"#,
        ),
    ] {
        let transport = ScriptedTransport {
            bodies: Arc::default(),
            send_outcomes: Arc::new(Mutex::new(std::collections::VecDeque::from([Err(
                http_client::Error::InvalidStatusCodeWithMessage(
                    reqwest::StatusCode::BAD_REQUEST,
                    err_body.to_owned(),
                ),
            )]))),
            stream_outcomes: Arc::default(),
        };
        let journal = Arc::new(Observations::default());
        let client =
            MeteredHttpClient::new(transport.clone(), "anthropic", WireProtocol::Anthropic);
        let context =
            MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
        context
            .scope(async {
                assert!(
                    client.send::<_, Bytes>(anthropic_req()).await.is_err(),
                    "{label} must surface original error"
                );
            })
            .await;
        assert_eq!(
            transport.bodies.lock().unwrap().len(),
            1,
            "{label} must not retry"
        );
    }
}

#[tokio::test]
async fn http_422_diagnostics_rejection_falls_back_once_via_error_param() {
    #[derive(Clone)]
    struct Reject422Transport {
        bodies: Arc<Mutex<Vec<Value>>>,
        outcomes: Arc<Mutex<std::collections::VecDeque<http_client::Result<Bytes>>>>,
    }

    impl HttpClientExt for Reject422Transport {
        fn send<T, U>(
            &self,
            request: Request<T>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            T: Into<Bytes> + Send,
            U: From<Bytes> + Send + 'static,
        {
            self.bodies
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&request.into_body().into()).unwrap());
            let outcome = self.outcomes.lock().unwrap().pop_front().unwrap();
            async move {
                let bytes = outcome?;
                let body: LazyBody<U> = Box::pin(async move { Ok(U::from(bytes)) });
                Ok(Response::builder().body(body).unwrap())
            }
        }

        fn send_multipart<U>(
            &self,
            _: Request<MultipartForm>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            U: From<Bytes> + Send + 'static,
        {
            std::future::ready(Err(http_client::Error::StreamEnded))
        }

        async fn send_streaming<T>(&self, _: Request<T>) -> http_client::Result<StreamingResponse>
        where
            T: Into<Bytes> + Send,
        {
            Err(http_client::Error::StreamEnded)
        }
    }

    let transport = Reject422Transport {
        bodies: Arc::default(),
        outcomes: Arc::new(Mutex::new(std::collections::VecDeque::from([
            Ok(Bytes::from_static(
                br#"{"id":"resp_422seed","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
            )),
            Err(http_client::Error::InvalidStatusCodeWithMessage(
                reqwest::StatusCode::UNPROCESSABLE_ENTITY,
                r#"{"error":{"type":"invalid_request_error","param":"prompt_cache_options.comparison_response_id","message":"unprocessable field"}}"#
                    .to_owned(),
            )),
            Ok(Bytes::from_static(
                br#"{"id":"resp_after422","usage":{"input_tokens":2100,"output_tokens":5,"input_tokens_details":{"cached_tokens":2000}}}"#,
            )),
        ]))),
    };
    let journal = Arc::new(Observations::default());
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":"hi"});
    tracked_send(
        &journal,
        &client,
        "https://api.openai.com/v1/responses",
        vec![body.clone(), body.clone()],
    )
    .await;

    let bodies = transport.bodies.lock().unwrap();
    assert_eq!(bodies.len(), 3);
    assert_eq!(
        bodies[1]["prompt_cache_options"],
        json!({"comparison_response_id": "resp_422seed"})
    );
    assert_eq!(bodies[2], body);
    assert_eq!(journal.begins.lock().unwrap().len(), 2);
    assert_eq!(journal.finals.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn late_rejection_of_older_comparison_id_preserves_newer_stored_id() {
    #[derive(Clone)]
    struct ConcurrentRejectTransport {
        bodies: Arc<Mutex<Vec<Value>>>,
        call_a_started: Arc<tokio::sync::Notify>,
        release_call_a: Arc<Mutex<Option<tokio::sync::oneshot::Receiver<()>>>>,
        call_index: Arc<AtomicUsize>,
    }

    impl HttpClientExt for ConcurrentRejectTransport {
        fn send<T, U>(
            &self,
            request: Request<T>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            T: Into<Bytes> + Send,
            U: From<Bytes> + Send + 'static,
        {
            let idx = self.call_index.fetch_add(1, Ordering::SeqCst);
            self.bodies
                .lock()
                .unwrap()
                .push(serde_json::from_slice(&request.into_body().into()).unwrap());
            let call_a_started = self.call_a_started.clone();
            let gate = if idx == 1 {
                self.release_call_a.lock().unwrap().take()
            } else {
                None
            };
            async move {
                match idx {
                    // Call 0: seeds R1 (resp_r1).
                    0 => {
                        let bytes = Bytes::from_static(
                            br#"{"id":"resp_r1","usage":{"input_tokens":2000,"output_tokens":5,"input_tokens_details":{"cached_tokens":0}}}"#,
                        );
                        Ok(Response::builder()
                            .body(Box::pin(async move { Ok(U::from(bytes)) }) as LazyBody<U>)
                            .unwrap())
                    }
                    // Call A (first send): stalls while Call B completes, then rejects R1 with 400.
                    1 => {
                        call_a_started.notify_one();
                        if let Some(gate) = gate {
                            let _ = gate.await;
                        }
                        Err(http_client::Error::InvalidStatusCodeWithMessage(
                            reqwest::StatusCode::BAD_REQUEST,
                            r#"{"error":{"type":"invalid_request_error","param":"prompt_cache_options.comparison_response_id","message":"comparison_response_id rejected"}}"#
                                .to_owned(),
                        ))
                    }
                    // Call B: succeeds and stores newer R2 (resp_r2).
                    2 => {
                        let bytes = Bytes::from_static(
                            br#"{"id":"resp_r2","usage":{"input_tokens":2100,"output_tokens":5,"input_tokens_details":{"cached_tokens":2000}}}"#,
                        );
                        Ok(Response::builder()
                            .body(Box::pin(async move { Ok(U::from(bytes)) }) as LazyBody<U>)
                            .unwrap())
                    }
                    // Call A (fallback retry) and Call C: succeed.
                    _ => {
                        let bytes = Bytes::from_static(
                            br#"{"id":"resp_later","usage":{"input_tokens":2200,"output_tokens":5,"input_tokens_details":{"cached_tokens":2000}}}"#,
                        );
                        Ok(Response::builder()
                            .body(Box::pin(async move { Ok(U::from(bytes)) }) as LazyBody<U>)
                            .unwrap())
                    }
                }
            }
        }

        fn send_multipart<U>(
            &self,
            _: Request<MultipartForm>,
        ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
        where
            U: From<Bytes> + Send + 'static,
        {
            std::future::ready(Err(http_client::Error::StreamEnded))
        }

        async fn send_streaming<T>(&self, _: Request<T>) -> http_client::Result<StreamingResponse>
        where
            T: Into<Bytes> + Send,
        {
            Err(http_client::Error::StreamEnded)
        }
    }

    let (tx, rx) = tokio::sync::oneshot::channel();
    let call_a_started = Arc::new(tokio::sync::Notify::new());
    let transport = ConcurrentRejectTransport {
        bodies: Arc::default(),
        call_a_started: call_a_started.clone(),
        release_call_a: Arc::new(Mutex::new(Some(rx))),
        call_index: Arc::default(),
    };
    let journal = Arc::new(Observations::default());
    let client = MeteredHttpClient::new(transport.clone(), "openai", WireProtocol::Responses);
    let context =
        MeteringContext::tracking_only(journal.clone(), UsageContext::system(AiFeature::Chat));
    let body = json!({"model":"gpt-6-astra","max_output_tokens":50,"input":"hi"});
    let req = || {
        Request::builder()
            .uri("https://api.openai.com/v1/responses")
            .body(Bytes::from(serde_json::to_vec(&body).unwrap()))
            .unwrap()
    };

    // Call 0 seeds R1.
    context
        .scope(async {
            client
                .send::<_, Bytes>(req())
                .await
                .unwrap()
                .into_body()
                .await
                .unwrap();
        })
        .await;

    // Call A reads R1 and stalls in flight.
    let req_a = req();
    let call_a = {
        let client = client.clone();
        let context = context.clone();
        tokio::spawn(async move {
            context
                .scope(async {
                    client
                        .send::<_, Bytes>(req_a)
                        .await
                        .unwrap()
                        .into_body()
                        .await
                        .unwrap()
                })
                .await
        })
    };
    call_a_started.notified().await;

    // Call B reads R1, succeeds, and stores R2.
    context
        .scope(async {
            client
                .send::<_, Bytes>(req())
                .await
                .unwrap()
                .into_body()
                .await
                .unwrap();
        })
        .await;

    // Release Call A so it receives 400 rejecting R1 and retries without diagnostics.
    tx.send(()).unwrap();
    call_a.await.unwrap();

    // Call C must still see R2 (resp_r2), not None.
    context
        .scope(async {
            client
                .send::<_, Bytes>(req())
                .await
                .unwrap()
                .into_body()
                .await
                .unwrap();
        })
        .await;

    let bodies = transport.bodies.lock().unwrap();
    // 0: Call 0, 1: Call A (R1), 2: Call B (R1), 3: Call A fallback (unmutated), 4: Call C (R2).
    assert_eq!(bodies.len(), 5);
    assert_eq!(
        bodies[1]["prompt_cache_options"],
        json!({"comparison_response_id": "resp_r1"})
    );
    assert_eq!(bodies[3], body);
    assert_eq!(
        bodies[4]["prompt_cache_options"],
        json!({"comparison_response_id": "resp_r2"})
    );
}
