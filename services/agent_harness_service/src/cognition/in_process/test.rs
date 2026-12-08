use super::*;
use agent_attribution::{
    context::{Attribution, scope_attribution},
    scope::SessionScope,
};
use ai_billing_core::{AdmissionFuture, DenyReason};
use ai_usage_core::AiFeature;
use cognition_core::MAX_PROMPT_BYTES;
use jev_classifier_core::{DecisionValidationError, QuestionError};
use roles_and_permissions_core::model::{
    ProductTier, RoleId, SubscriptionStatus, UserRolesAndPermissionsError,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    future::Future,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|cognition-in-process@example.com".to_owned()).unwrap()
}

fn generation_request() -> GenerateObjectRequest {
    GenerateObjectRequest {
        prompt: "Extract the total from: Total USD 42.".into(),
        system: None,
        model: None,
        schema: json!({
            "type": "object",
            "properties": { "total": { "type": "number" } },
            "required": ["total"],
            "additionalProperties": false,
        }),
    }
}

fn decision_request() -> DecisionRequest {
    DecisionRequest {
        input: json!({ "body": "Can you approve this today?" }),
        questions: BTreeMap::from([("needsReply".into(), "Does it request a response?".into())]),
    }
}

fn cognition_error(report: &Report) -> CognitionError {
    *report
        .downcast_current_context::<CognitionError>()
        .unwrap_or_else(|| panic!("expected CognitionError, got: {report:?}"))
}

#[derive(Clone)]
enum PermissionsBehavior {
    Allow(HashSet<PermissionId>),
    Fail,
    Pending,
}

#[derive(Clone)]
struct FakePermissions {
    behavior: PermissionsBehavior,
    calls: Arc<AtomicUsize>,
}

impl FakePermissions {
    fn new(behavior: PermissionsBehavior) -> Self {
        Self {
            behavior,
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn free() -> Self {
        Self::new(PermissionsBehavior::Allow(HashSet::new()))
    }

    fn professional() -> Self {
        Self::new(PermissionsBehavior::Allow(HashSet::from([
            PermissionId::ReadProfessionalFeatures,
        ])))
    }

    fn failing() -> Self {
        Self::new(PermissionsBehavior::Fail)
    }

    fn pending() -> Self {
        Self::new(PermissionsBehavior::Pending)
    }
}

impl UserRolesAndPermissionsService for FakePermissions {
    async fn get_user_roles(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<HashSet<RoleId>, UserRolesAndPermissionsError> {
        Ok(HashSet::new())
    }

    async fn get_user_permissions(
        &self,
        _user_id: &MacroUserIdStr<'_>,
    ) -> Result<HashSet<PermissionId>, UserRolesAndPermissionsError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match &self.behavior {
            PermissionsBehavior::Allow(permissions) => Ok(permissions.clone()),
            PermissionsBehavior::Fail => Err(UserRolesAndPermissionsError::StorageLayerError(
                anyhow::anyhow!("permissions database unreachable"),
            )),
            PermissionsBehavior::Pending => std::future::pending().await,
        }
    }

    async fn update_user_roles_and_permissions_for_subscription(
        &self,
        _user_id: &MacroUserIdStr<'_>,
        _status: SubscriptionStatus,
        _tier: ProductTier,
    ) -> Result<(), UserRolesAndPermissionsError> {
        Ok(())
    }

    async fn dangerous_upsert_roles_for_user(
        &self,
        _user_id: &MacroUserIdStr<'_>,
        _role_ids: non_empty::NonEmpty<&[RoleId]>,
    ) -> Result<(), UserRolesAndPermissionsError> {
        Ok(())
    }

    async fn dangerous_remove_roles_from_user(
        &self,
        _user_id: &MacroUserIdStr<'_>,
        _role_ids: &non_empty::NonEmpty<&[RoleId]>,
    ) -> Result<(), UserRolesAndPermissionsError> {
        Ok(())
    }
}

enum AdmissionBehavior {
    Result(Result<(), AiAdmissionError>),
    Pending,
}

struct FakeAdmission {
    behavior: AdmissionBehavior,
    calls: Mutex<Vec<(String, AiFeature)>>,
}

impl FakeAdmission {
    fn new(behavior: AdmissionBehavior) -> Arc<Self> {
        Arc::new(Self {
            behavior,
            calls: Mutex::new(Vec::new()),
        })
    }

    fn ok() -> Arc<Self> {
        Self::new(AdmissionBehavior::Result(Ok(())))
    }

    fn err(error: AiAdmissionError) -> Arc<Self> {
        Self::new(AdmissionBehavior::Result(Err(error)))
    }

    fn pending() -> Arc<Self> {
        Self::new(AdmissionBehavior::Pending)
    }
}

impl AiAdmissionService for FakeAdmission {
    fn admit<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
        feature: AiFeature,
    ) -> AdmissionFuture<'a> {
        self.calls.lock().unwrap().push((user.to_string(), feature));
        match self.behavior {
            AdmissionBehavior::Result(result) => Box::pin(async move { result }),
            AdmissionBehavior::Pending => Box::pin(std::future::pending()),
        }
    }
}

#[derive(Debug, PartialEq)]
struct RecordedCompletion {
    owner: String,
    model: String,
    system_prompt: String,
    prompt: String,
    schema_name: String,
    schema: Value,
    thinking: CompletionThinking,
    session: Option<uuid::Uuid>,
    metering_present: bool,
    withheld: bool,
}

enum CompletionBehavior {
    Ok(Value),
    Err(fn() -> ToolFreeCompletionError),
    Pending,
}

struct FakeToolFreeCompletion {
    behavior: CompletionBehavior,
    calls: Mutex<Vec<RecordedCompletion>>,
}

impl FakeToolFreeCompletion {
    fn new(behavior: CompletionBehavior) -> Arc<Self> {
        Arc::new(Self {
            behavior,
            calls: Mutex::new(Vec::new()),
        })
    }

    fn ok(value: Value) -> Arc<Self> {
        Self::new(CompletionBehavior::Ok(value))
    }

    fn err(make_err: fn() -> ToolFreeCompletionError) -> Arc<Self> {
        Self::new(CompletionBehavior::Err(make_err))
    }

    fn pending() -> Arc<Self> {
        Self::new(CompletionBehavior::Pending)
    }
}

#[async_trait]
impl ToolFreeCompletion for FakeToolFreeCompletion {
    async fn complete(
        &self,
        owner: MacroUserIdStr<'static>,
        request: ToolFreeRequest,
    ) -> Result<Value, ToolFreeCompletionError> {
        self.calls.lock().unwrap().push(RecordedCompletion {
            owner: owner.to_string(),
            model: request.model,
            system_prompt: request.system_prompt,
            prompt: request.prompt,
            schema_name: request.schema.name,
            schema: request.schema.schema,
            thinking: request.thinking,
            session: request.session,
            metering_present: agent_loop::MeteringContext::current().is_some(),
            withheld: genai_telemetry::content_withheld(),
        });
        match &self.behavior {
            CompletionBehavior::Ok(value) => Ok(value.clone()),
            CompletionBehavior::Err(make_err) => Err(make_err()),
            CompletionBehavior::Pending => std::future::pending().await,
        }
    }
}

enum DecisionBehavior {
    Ok(DecisionResponse),
    Err(DecisionError),
    Pending,
}

struct FakeDecisions {
    behavior: DecisionBehavior,
    calls: Mutex<Vec<(String, DecisionRequest)>>,
}

impl FakeDecisions {
    fn new(behavior: DecisionBehavior) -> Arc<Self> {
        Arc::new(Self {
            behavior,
            calls: Mutex::new(Vec::new()),
        })
    }

    fn ok(probabilities: BTreeMap<String, f32>) -> Arc<Self> {
        Self::new(DecisionBehavior::Ok(DecisionResponse { probabilities }))
    }

    fn err(error: DecisionError) -> Arc<Self> {
        Self::new(DecisionBehavior::Err(error))
    }

    fn pending() -> Arc<Self> {
        Self::new(DecisionBehavior::Pending)
    }
}

#[async_trait]
impl DecisionService for FakeDecisions {
    async fn decide(
        &self,
        owner: MacroUserIdStr<'static>,
        request: DecisionRequest,
    ) -> Result<DecisionResponse, DecisionError> {
        self.calls
            .lock()
            .unwrap()
            .push((owner.to_string(), request));
        match &self.behavior {
            DecisionBehavior::Ok(response) => Ok(response.clone()),
            DecisionBehavior::Err(error) => Err(*error),
            DecisionBehavior::Pending => std::future::pending().await,
        }
    }
}

fn build_cognition(
    permissions: FakePermissions,
    admission: Arc<FakeAdmission>,
    completions: Arc<FakeToolFreeCompletion>,
    decisions: Arc<FakeDecisions>,
) -> InProcessCognition<FakePermissions> {
    InProcessCognition::new(permissions, admission, completions, decisions).unwrap()
}

#[tokio::test]
async fn generate_object_uses_default_free_model_and_forwards_owner_and_system() {
    let admission = FakeAdmission::ok();
    let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
    let decisions = FakeDecisions::ok(BTreeMap::new());
    let cognition = build_cognition(
        FakePermissions::free(),
        admission.clone(),
        completions.clone(),
        decisions,
    );

    let mut request = generation_request();
    request.system = Some("Preserve exact numeric values.".into());
    let expected_schema = request.schema.clone();
    let response = cognition.generate_object(&owner(), request).await.unwrap();

    assert_eq!(response.object, json!({ "total": 42 }));
    assert_eq!(
        *admission.calls.lock().unwrap(),
        [(owner().to_string(), AiFeature::DynamicCompletionsApi)]
    );
    let recorded = completions.calls.lock().unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].owner, owner().as_ref());
    assert_eq!(recorded[0].model, ai_chat_core::models::FREE_MODEL);
    assert_eq!(recorded[0].schema_name, "result");
    assert_eq!(recorded[0].schema, expected_schema);
    assert_eq!(recorded[0].thinking, CompletionThinking::Default);
    assert_eq!(recorded[0].session, None);
    assert!(
        recorded[0]
            .system_prompt
            .starts_with(&agent_prompts::BASE_PROMPT.to_string())
    );
    assert!(
        recorded[0]
            .system_prompt
            .ends_with("\nPreserve exact numeric values.")
    );
}

#[tokio::test]
async fn generate_object_enforces_model_entitlement_and_resolves_retired_models() {
    // Free user is refused paid models (including retired paid aliases) before admission.
    for model in ["anthropic/claude-sonnet-5-5", "openai/gpt-6.1-sol"] {
        let admission = FakeAdmission::ok();
        let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
        let cognition = build_cognition(
            FakePermissions::free(),
            admission.clone(),
            completions.clone(),
            FakeDecisions::ok(BTreeMap::new()),
        );
        let mut request = generation_request();
        request.model = Some(ModelId::try_from(model.to_owned()).unwrap());
        let error = cognition
            .generate_object(&owner(), request)
            .await
            .unwrap_err();
        assert!(matches!(cognition_error(&error), CognitionError::Forbidden));
        assert!(admission.calls.lock().unwrap().is_empty());
        assert!(completions.calls.lock().unwrap().is_empty());
    }

    // Professional user may use paid models and retired aliases resolve to replacements.
    let admission = FakeAdmission::ok();
    let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
    let cognition = build_cognition(
        FakePermissions::professional(),
        admission.clone(),
        completions.clone(),
        FakeDecisions::ok(BTreeMap::new()),
    );
    let mut request = generation_request();
    request.model = Some(ModelId::try_from("openai/gpt-6.1-sol".to_owned()).unwrap());
    cognition.generate_object(&owner(), request).await.unwrap();
    assert_eq!(
        completions.calls.lock().unwrap()[0].model,
        "openai/gpt-6.2-sol"
    );

    // Permission lookup failures match HTTP 500 -> CognitionError::InvalidResponse.
    let admission = FakeAdmission::ok();
    let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
    let cognition = build_cognition(
        FakePermissions::failing(),
        admission.clone(),
        completions.clone(),
        FakeDecisions::ok(BTreeMap::new()),
    );
    let error = cognition
        .generate_object(&owner(), generation_request())
        .await
        .unwrap_err();
    assert!(matches!(
        cognition_error(&error),
        CognitionError::InvalidResponse
    ));
    assert!(!format!("{error:?}").contains("permissions database unreachable"));
    assert!(admission.calls.lock().unwrap().is_empty());
    assert!(completions.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn generate_object_validates_input_and_schema_before_admission_and_completion() {
    let permissions = FakePermissions::free();
    let admission = FakeAdmission::ok();
    let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
    let cognition = build_cognition(
        permissions.clone(),
        admission.clone(),
        completions.clone(),
        FakeDecisions::ok(BTreeMap::new()),
    );

    // Oversized prompt fails fast before touching permissions, admission, or completion.
    let mut oversized = generation_request();
    oversized.prompt = "x".repeat(MAX_PROMPT_BYTES + 1);
    let error = cognition
        .generate_object(&owner(), oversized)
        .await
        .unwrap_err();
    assert!(matches!(
        cognition_error(&error),
        CognitionError::InvalidInput(_)
    ));
    assert_eq!(permissions.calls.load(Ordering::SeqCst), 0);
    assert!(admission.calls.lock().unwrap().is_empty());
    assert!(completions.calls.lock().unwrap().is_empty());

    // Invalid JSON Schema fails with Rejected (matching HTTP 400) before admission.
    let mut bad_schema = generation_request();
    bad_schema.schema = json!({
        "type": "object",
        "properties": { "a": { "type": "not-a-json-type" } }
    });
    let error = cognition
        .generate_object(&owner(), bad_schema)
        .await
        .unwrap_err();
    assert!(matches!(cognition_error(&error), CognitionError::Rejected));
    assert!(admission.calls.lock().unwrap().is_empty());
    assert!(completions.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn generate_object_respects_generation_session_scope_attribution() {
    let admission = FakeAdmission::ok();
    let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
    let cognition = build_cognition(
        FakePermissions::free(),
        admission.clone(),
        completions.clone(),
        FakeDecisions::ok(BTreeMap::new()),
    );

    let session_id = uuid::Uuid::now_v7();
    let generation_scope = Attribution {
        correlation_id: Some(uuid::Uuid::now_v7()),
        session_id: Some(session_id),
        scope: Some(SessionScope::Generation),
        ..Attribution::default()
    };
    scope_attribution(
        generation_scope,
        cognition.generate_object(&owner(), generation_request()),
    )
    .await
    .unwrap();

    let no_send_scope = Attribution {
        scope: Some(SessionScope::NoSend),
        ..generation_scope
    };
    scope_attribution(
        no_send_scope,
        cognition.generate_object(&owner(), generation_request()),
    )
    .await
    .unwrap();

    assert_eq!(
        *admission.calls.lock().unwrap(),
        [
            (owner().to_string(), AiFeature::NonBillableAgentSession),
            (owner().to_string(), AiFeature::DynamicCompletionsApi),
        ]
    );
    let recorded = completions.calls.lock().unwrap();
    assert_eq!(recorded[0].session, Some(session_id));
    assert_eq!(recorded[1].session, None);
}

#[tokio::test]
async fn generate_object_maps_admission_and_completion_errors_without_leaking_details() {
    for (admission_error, expected) in [
        (
            AiAdmissionError::Denied(DenyReason::AllowanceExhausted),
            "allowance",
        ),
        (
            AiAdmissionError::Denied(DenyReason::FreeAllowanceExhausted),
            "allowance",
        ),
        (
            AiAdmissionError::Denied(DenyReason::OverageLimitReached),
            "allowance",
        ),
        (
            AiAdmissionError::Denied(DenyReason::OveragePaymentFailed),
            "allowance",
        ),
        (AiAdmissionError::Unavailable, "busy"),
    ] {
        let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
        let cognition = build_cognition(
            FakePermissions::free(),
            FakeAdmission::err(admission_error),
            completions.clone(),
            FakeDecisions::ok(BTreeMap::new()),
        );
        let error = cognition
            .generate_object(&owner(), generation_request())
            .await
            .unwrap_err();
        assert!(
            error.to_string().contains(expected),
            "{admission_error:?}: {error}"
        );
        assert!(completions.calls.lock().unwrap().is_empty());
    }

    let tool_free_cases: [(fn() -> ToolFreeCompletionError, fn(CognitionError) -> bool); 3] = [
        (
            || ToolFreeCompletionError::Busy,
            |e| matches!(e, CognitionError::Busy),
        ),
        (
            || ToolFreeCompletionError::Timeout,
            |e| matches!(e, CognitionError::Timeout),
        ),
        (
            || {
                ToolFreeCompletionError::Failed(anyhow::anyhow!(
                    "secret provider credential and private prompt"
                ))
            },
            |e| matches!(e, CognitionError::InvalidResponse),
        ),
    ];
    for (make_error, check) in tool_free_cases {
        let cognition = build_cognition(
            FakePermissions::free(),
            FakeAdmission::ok(),
            FakeToolFreeCompletion::err(make_error),
            FakeDecisions::ok(BTreeMap::new()),
        );
        let error = cognition
            .generate_object(&owner(), generation_request())
            .await
            .unwrap_err();
        assert!(check(cognition_error(&error)), "{error:?}");
        assert!(!format!("{error:?}").contains("secret provider"));
        assert!(!format!("{error:?}").contains("private prompt"));
    }
}

#[tokio::test]
async fn generate_object_bounds_response_size_and_requires_json_object() {
    // Raw object fits under 1 MiB on its own, but crosses 1 MiB with the
    // `/structured-completion` response envelope (`{"outcome":...,"toolActivity":[]}`).
    let envelope_overflow = json!({ "b": "x".repeat(MAX_RESPONSE_BYTES - 20) });
    assert!(serde_json::to_vec(&envelope_overflow).unwrap().len() < MAX_RESPONSE_BYTES);
    for (value, expected) in [
        (json!([1, 2, 3]), "invalid or interrupted"),
        (json!("text"), "invalid or interrupted"),
        (json!(42), "invalid or interrupted"),
        (json!(null), "invalid or interrupted"),
        (envelope_overflow, "response is too large"),
    ] {
        let cognition = build_cognition(
            FakePermissions::free(),
            FakeAdmission::ok(),
            FakeToolFreeCompletion::ok(value),
            FakeDecisions::ok(BTreeMap::new()),
        );
        let error = cognition
            .generate_object(&owner(), generation_request())
            .await
            .unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[tokio::test]
async fn decide_forwards_exact_owner_and_maps_every_decision_error() {
    let decisions = FakeDecisions::ok(BTreeMap::from([("needsReply".into(), 0.9)]));
    let cognition = build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        FakeToolFreeCompletion::ok(json!({})),
        decisions.clone(),
    );

    let response = cognition
        .decide(&owner(), decision_request())
        .await
        .unwrap();
    assert_eq!(response.probabilities["needsReply"], 0.9);
    let recorded = decisions.calls.lock().unwrap();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].0, owner().as_ref());
    assert_eq!(recorded[0].1.input, decision_request().input);
    assert_eq!(recorded[0].1.questions, decision_request().questions);

    // Invalid request fails before calling DecisionService.
    let decisions = FakeDecisions::ok(BTreeMap::new());
    let cognition = build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        FakeToolFreeCompletion::ok(json!({})),
        decisions.clone(),
    );
    let mut empty = decision_request();
    empty.questions.clear();
    assert!(cognition.decide(&owner(), empty).await.is_err());
    assert!(decisions.calls.lock().unwrap().is_empty());

    // Exhaustive error parity with HTTP `/decisions` + `CognitionClient`.
    let decision_cases: [(DecisionError, fn(CognitionError) -> bool); 12] = [
        (
            DecisionError::InvalidRequest(DecisionValidationError::Question(QuestionError::Empty)),
            |e| matches!(e, CognitionError::Rejected),
        ),
        (
            DecisionError::Admission(AiAdmissionError::Denied(DenyReason::AllowanceExhausted)),
            |e| matches!(e, CognitionError::AllowanceExceeded),
        ),
        (
            DecisionError::Admission(AiAdmissionError::Unavailable),
            |e| matches!(e, CognitionError::Busy),
        ),
        (DecisionError::Unavailable, |e| {
            matches!(e, CognitionError::Busy)
        }),
        (DecisionError::Busy, |e| matches!(e, CognitionError::Busy)),
        (DecisionError::Timeout, |e| {
            matches!(e, CognitionError::Timeout)
        }),
        (DecisionError::Provider(JevError::Unavailable), |e| {
            matches!(e, CognitionError::Busy)
        }),
        (DecisionError::Provider(JevError::NoQuestions), |e| {
            matches!(e, CognitionError::InvalidResponse)
        }),
        (DecisionError::Provider(JevError::TooManyQuestions), |e| {
            matches!(e, CognitionError::InvalidResponse)
        }),
        (DecisionError::Provider(JevError::Rejected), |e| {
            matches!(e, CognitionError::InvalidResponse)
        }),
        (DecisionError::Provider(JevError::InvalidResponse), |e| {
            matches!(e, CognitionError::InvalidResponse)
        }),
        (DecisionError::Failed, |e| {
            matches!(e, CognitionError::InvalidResponse)
        }),
    ];
    for (decision_error, check) in decision_cases {
        let cognition = build_cognition(
            FakePermissions::free(),
            FakeAdmission::ok(),
            FakeToolFreeCompletion::ok(json!({})),
            FakeDecisions::err(decision_error),
        );
        let error = cognition
            .decide(&owner(), decision_request())
            .await
            .unwrap_err();
        assert!(
            check(cognition_error(&error)),
            "{decision_error:?}: {error:?}"
        );
    }
}

#[tokio::test]
async fn decide_rejects_malformed_and_oversized_responses() {
    for invalid_probabilities in [
        BTreeMap::new(),
        BTreeMap::from([("other".into(), 0.5)]),
        BTreeMap::from([("needsReply".into(), 1.1)]),
        BTreeMap::from([("needsReply".into(), -0.1)]),
        BTreeMap::from([("needsReply".into(), f32::NAN)]),
        BTreeMap::from([("needsReply".into(), f32::INFINITY)]),
        BTreeMap::from([("needsReply".into(), 0.8), ("extra".into(), 0.3)]),
    ] {
        let cognition = build_cognition(
            FakePermissions::free(),
            FakeAdmission::ok(),
            FakeToolFreeCompletion::ok(json!({})),
            FakeDecisions::ok(invalid_probabilities),
        );
        let error = cognition
            .decide(&owner(), decision_request())
            .await
            .unwrap_err();
        assert!(matches!(
            cognition_error(&error),
            CognitionError::InvalidResponse
        ));
    }

    let huge_key = "k".repeat(MAX_RESPONSE_BYTES + 1);
    let cognition = build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        FakeToolFreeCompletion::ok(json!({})),
        FakeDecisions::ok(BTreeMap::from([(huge_key, 0.5)])),
    );
    let error = cognition
        .decide(&owner(), decision_request())
        .await
        .unwrap_err();
    assert!(matches!(
        cognition_error(&error),
        CognitionError::ResponseTooLarge
    ));
}

#[tokio::test(start_paused = true)]
async fn deadlines_bound_stalled_generate_object_and_decide() {
    async fn assert_times_out<T: std::fmt::Debug>(fut: impl Future<Output = Result<T, Report>>) {
        let start = tokio::time::Instant::now();
        let error = fut.await.unwrap_err();
        assert!(matches!(cognition_error(&error), CognitionError::Timeout));
        assert_eq!(start.elapsed(), REQUEST_TIMEOUT);
    }

    // Stalled permissions lookup
    let cognition = build_cognition(
        FakePermissions::pending(),
        FakeAdmission::ok(),
        FakeToolFreeCompletion::ok(json!({ "total": 42 })),
        FakeDecisions::ok(BTreeMap::new()),
    );
    assert_times_out(cognition.generate_object(&owner(), generation_request())).await;

    // Stalled admission
    let cognition = build_cognition(
        FakePermissions::free(),
        FakeAdmission::pending(),
        FakeToolFreeCompletion::ok(json!({ "total": 42 })),
        FakeDecisions::ok(BTreeMap::new()),
    );
    assert_times_out(cognition.generate_object(&owner(), generation_request())).await;

    // Stalled completion
    let cognition = build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        FakeToolFreeCompletion::pending(),
        FakeDecisions::ok(BTreeMap::new()),
    );
    assert_times_out(cognition.generate_object(&owner(), generation_request())).await;

    // Stalled decision
    let cognition = build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        FakeToolFreeCompletion::ok(json!({})),
        FakeDecisions::pending(),
    );
    assert_times_out(cognition.decide(&owner(), decision_request())).await;
}

#[tokio::test]
async fn spans_preserve_trace_continuity_and_omit_user_and_prompt_content() {
    let spans = crate::test_spans::exported_spans();
    let user_canary = "canary-user-cognition-span@example.com";
    let user = MacroUserIdStr::try_from(format!("macro|{user_canary}")).unwrap();
    let prompt_canary = "CANARY_PROMPT_SECRET_9481";
    let system_canary = "CANARY_SYSTEM_SECRET_7263";
    let schema_canary = "CANARY_SCHEMA_FIELD_5512";
    let input_canary = "CANARY_DECISION_INPUT_3194";
    let question_canary = "CANARY_DECISION_QUESTION_8820";
    let test_marker = uuid::Uuid::now_v7().to_string();

    let cognition = build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        FakeToolFreeCompletion::ok(json!({ schema_canary: "ok" })),
        FakeDecisions::ok(BTreeMap::from([("q".into(), 0.75)])),
    );

    let failing = build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        FakeToolFreeCompletion::err(|| {
            ToolFreeCompletionError::Failed(anyhow::anyhow!(
                "CANARY_PROVIDER_SECRET_4410 CANARY_PROMPT_SECRET_9481"
            ))
        }),
        FakeDecisions::err(DecisionError::Provider(JevError::Rejected)),
    );

    let gen_req = || GenerateObjectRequest {
        prompt: prompt_canary.into(),
        system: Some(system_canary.into()),
        model: None,
        schema: json!({
            "type": "object",
            "properties": { schema_canary: { "type": "string" } },
        }),
    };
    let dec_req = || DecisionRequest {
        input: json!({ "text": input_canary }),
        questions: BTreeMap::from([("q".into(), question_canary.into())]),
    };

    let parent = tracing::info_span!("cognition_in_process_span_test", test_marker = %test_marker);
    async {
        cognition.generate_object(&user, gen_req()).await.unwrap();
        cognition.decide(&user, dec_req()).await.unwrap();
        assert!(failing.generate_object(&user, gen_req()).await.is_err());
        assert!(failing.decide(&user, dec_req()).await.is_err());
    }
    .instrument(parent)
    .await;

    spans.provider.force_flush().unwrap();
    let exported = spans.exporter.get_finished_spans().unwrap();
    let parent_span = exported
        .iter()
        .find(|span| {
            span.name == "cognition_in_process_span_test"
                && span.attributes.iter().any(|attr| {
                    attr.key.as_str() == "test_marker"
                        && attr.value == opentelemetry::Value::String(test_marker.clone().into())
                })
        })
        .expect("parent span exported");

    let children: Vec<_> = exported
        .iter()
        .filter(|span| {
            span.name == "cognition"
                && span.parent_span_id == parent_span.span_context.span_id()
                && span.span_context.trace_id() == parent_span.span_context.trace_id()
        })
        .collect();
    assert_eq!(children.len(), 4);

    let operations: HashSet<String> = children
        .iter()
        .filter_map(|span| {
            span.attributes
                .iter()
                .find(|attr| attr.key.as_str() == "operation")
                .map(|attr| attr.value.as_str().into_owned())
        })
        .collect();
    assert_eq!(
        operations,
        HashSet::from(["generate_object".to_owned(), "decide".to_owned()])
    );

    let forbidden = [
        user_canary,
        prompt_canary,
        system_canary,
        schema_canary,
        input_canary,
        question_canary,
        "CANARY_PROVIDER_SECRET_4410",
    ];
    for span in children {
        let serialized = format!("{:?} {:?}", span.attributes, span.events);
        for secret in forbidden {
            assert!(
                !serialized.contains(secret),
                "span leaked forbidden content `{secret}`: {serialized}"
            );
        }
    }
}

#[tokio::test]
async fn tool_cognition_context_dispatches_in_process_without_http() {
    let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
    let decisions = FakeDecisions::ok(BTreeMap::from([("needsReply".into(), 0.85)]));
    let cognition: Arc<dyn Cognition> = Arc::new(build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        completions.clone(),
        decisions.clone(),
    ));
    let context = agent_tools::ToolCognitionToolContext {
        service: Some(cognition),
    };
    let service = context.service.as_deref().expect("cognition service wired");

    let generate_out = service
        .generate_object(&owner(), generation_request())
        .await
        .unwrap();
    assert_eq!(generate_out.object, json!({ "total": 42 }));
    assert_eq!(completions.calls.lock().unwrap().len(), 1);

    let decide_out = service.decide(&owner(), decision_request()).await.unwrap();
    assert_eq!(decide_out.probabilities["needsReply"], 0.85);
    assert_eq!(decisions.calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn generate_object_isolates_outer_metering_context_and_keeps_withhold_content() {
    let completions = FakeToolFreeCompletion::ok(json!({ "total": 42 }));
    let cognition = build_cognition(
        FakePermissions::free(),
        FakeAdmission::ok(),
        completions.clone(),
        FakeDecisions::ok(BTreeMap::new()),
    );
    let outer_metering = agent_loop::MeteringContext::new(
        ai_usage_core::financial::FinancialMode::Activated,
        ai_usage_core::financial::FinancialCapability::Unavailable,
        ai_usage_core::UsageContext::new(AiFeature::Chat, owner()),
        vec![],
    );
    let response = outer_metering
        .scope(genai_telemetry::withhold_content(
            cognition.generate_object(&owner(), generation_request()),
        ))
        .await
        .unwrap();
    assert_eq!(response.object, json!({ "total": 42 }));
    let recorded = completions.calls.lock().unwrap();
    assert_eq!(recorded.len(), 1);
    assert!(!recorded[0].metering_present);
    assert!(recorded[0].withheld);
}

#[test]
fn agent_harness_wiring_replaces_loopback_http_cognition_clients() {
    let cognition_server_code: String = include_str!("../server.rs")
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !cognition_server_code.contains("build_cognition_tool_context"),
        "cognition/server.rs must wire InProcessCognition instead of HTTP CognitionClient"
    );
    assert!(
        !cognition_server_code.contains("CognitionClient"),
        "cognition/server.rs must not construct CognitionClient"
    );

    let harness_lib = include_str!("../../lib.rs");
    let override_pos = harness_lib
        .find("tool_context.cognition_tool_context = agent_tools::ToolCognitionToolContext")
        .expect("lib.rs must override tool_context.cognition_tool_context");
    for consumer in [
        "routine_code::SdkRoutineCode::new",
        "public_mcp::router",
        "internal_mcp::router",
        "RigTurnEngine::new",
    ] {
        let consumer_pos = harness_lib
            .find(consumer)
            .unwrap_or_else(|| panic!("expected consumer `{consumer}` in lib.rs"));
        assert!(
            override_pos < consumer_pos,
            "cognition_tool_context must be overridden before `{consumer}`"
        );
    }
}
