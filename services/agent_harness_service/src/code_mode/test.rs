use super::*;
use agent_session_core::model::AgentSessionId;
use agent_session_core::testing::test_agent_session;
use std::{
    future::Future,
    pin::Pin,
    sync::atomic::{AtomicUsize, Ordering},
};
struct Gate {
    verdict: NativeToolVerdict,
    calls: AtomicUsize,
}
impl NativeToolGate for Gate {
    fn check<'a>(
        &'a self,
        _: AgentSessionId,
        name: &'a str,
        args: &'a serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
        assert_eq!(name, "ExecuteCode");
        assert_eq!(args["source"], "fixture");
        assert_eq!(args["turn_id"], macro_uuid::Uuid::from_u128(1).to_string());
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { self.verdict.clone() })
    }

    fn refuse_remote_mcp<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { None })
    }
}
#[tokio::test]
async fn owner_approval_is_required_before_credentials_and_cancel_skips_gate() {
    let session = test_agent_session(AgentSessionId::new());
    let identity = ExecutionIdentity {
        execution: agent_code_mode_core::ExecutionId::mint(),
        acting_as: ai_toolset::actor::ToolActor::Owner,
        session: session.id,
        conversation: session.conversation_id(),
        agent_id: session.bot_id,
        owner: session.owner_user().unwrap().clone(),
        turn: macro_uuid::Uuid::from_u128(1),
    };
    let gate = Gate {
        verdict: NativeToolVerdict::Refuse("Owner declined".into()),
        calls: AtomicUsize::new(0),
    };
    assert!(matches!(
        approve_run(&gate, &identity, "fixture", &CancellationToken::new()).await,
        Err(CodeModeError::Invalid(_))
    ));
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(
        approve_run(&gate, &identity, "fixture", &cancel).await,
        Err(CodeModeError::Forbidden)
    ));
    assert_eq!(gate.calls.load(Ordering::SeqCst), 1);
    let gate = Gate {
        verdict: NativeToolVerdict::RunAs(session.owner_user().unwrap().clone()),
        calls: AtomicUsize::new(0),
    };
    assert!(
        approve_run(&gate, &identity, "fixture", &CancellationToken::new())
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn execution_credentials_use_the_gate_resolved_requester() {
    let session = test_agent_session(AgentSessionId::new());
    let requester =
        macro_user_id::user_id::MacroUserIdStr::try_from_email("requester@example.com").unwrap();
    let identity = ExecutionIdentity {
        execution: agent_code_mode_core::ExecutionId::mint(),
        acting_as: ai_toolset::actor::ToolActor::Requester,
        session: session.id,
        conversation: session.conversation_id(),
        owner: session.owner_user().unwrap().clone(),
        agent_id: session.bot_id,
        turn: macro_uuid::Uuid::from_u128(1),
    };
    let gate = Gate {
        verdict: NativeToolVerdict::RunAs(requester.clone()),
        calls: AtomicUsize::new(0),
    };
    assert_eq!(
        approve_run(&gate, &identity, "fixture", &CancellationToken::new())
            .await
            .unwrap(),
        requester
    );
}

/// Every session is a generation session, or none is.
struct Scopes(Option<SessionScope>);

#[async_trait]
impl SessionScopes for Scopes {
    async fn scope(&self, _: uuid::Uuid) -> Result<Option<SessionScope>, rootcause::Report> {
        Ok(self.0)
    }
}

/// Lets everything run.
struct Open;

impl NativeToolGate for Open {
    fn check<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
        _: &'a serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
        Box::pin(async { NativeToolVerdict::Run })
    }

    fn refuse_remote_mcp<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

/// A generation session's native tools are code mode's and finding tools
/// only; any other session's go to the owner's gate as before.
#[tokio::test]
async fn a_generation_session_uses_only_code_and_finding_tools() {
    let gate = |scope| ScopedToolGate {
        inner: Arc::new(Open),
        scopes: Arc::new(Scopes(scope)),
    };
    let session = AgentSessionId::new();
    let args = serde_json::json!({});
    let generation = gate(Some(SessionScope::Generation));
    for tool in [
        "ExecuteCode",
        "DescribeCodeTools",
        "ReadCodeDocs",
        "SearchTools",
        "LoadTools",
    ] {
        assert_eq!(
            generation.check(session, tool, &args).await,
            NativeToolVerdict::Run,
            "{tool}"
        );
    }
    for tool in [
        "SendConfirmedEmail",
        "SendChannelMessage",
        "CreateMemory",
        "WebFetch",
        "Subagent",
    ] {
        assert!(
            matches!(
                generation.check(session, tool, &args).await,
                NativeToolVerdict::Refuse(_)
            ),
            "{tool}"
        );
    }
    assert_eq!(
        gate(None).check(session, "SendConfirmedEmail", &args).await,
        NativeToolVerdict::Run
    );
}

/// The tools that use nobody's access (the web, Macro's help) are outside
/// every scope, `NoSend` included: a run that sends nothing could send data
/// out in a URL. The engine asks this gate about them (`GatedToolSet`).
#[tokio::test]
async fn a_scoped_session_uses_no_web_or_help_tool() {
    let gate = |scope| ScopedToolGate {
        inner: Arc::new(Open),
        scopes: Arc::new(Scopes(scope)),
    };
    let session = AgentSessionId::new();
    let args = serde_json::json!({});
    for scope in [SessionScope::NoSend, SessionScope::Generation] {
        for tool in ["WebSearch", "WebFetch", "SelfKnowledge"] {
            assert!(
                matches!(
                    gate(Some(scope)).check(session, tool, &args).await,
                    NativeToolVerdict::Refuse(_)
                ),
                "{scope:?} {tool}"
            );
        }
    }
    assert_eq!(
        gate(None).check(session, "WebFetch", &args).await,
        NativeToolVerdict::Run
    );
}

#[tokio::test]
async fn a_scoped_session_refuses_all_five_subagent_tools() {
    const SUBAGENT_TOOLS: [&str; 5] =
        ["Delegate", "StopRun", "MessageRun", "SearchRuns", "ReadRun"];
    let gate = |scope| ScopedToolGate {
        inner: Arc::new(Open),
        scopes: Arc::new(Scopes(scope)),
    };
    let session = AgentSessionId::new();
    let args = serde_json::json!({"acting_as": "owner"});
    for scope in [
        SessionScope::Generation,
        SessionScope::NoSend,
        SessionScope::DryRun,
        SessionScope::ArtifactView,
        SessionScope::ArtifactUse,
    ] {
        let scoped_gate = gate(Some(scope));
        for tool in SUBAGENT_TOOLS {
            assert!(
                matches!(
                    scoped_gate.check(session, tool, &args).await,
                    NativeToolVerdict::Refuse(_)
                ),
                "{scope:?} must refuse {tool}"
            );
        }
    }
    let unreadable = ScopedToolGate {
        inner: Arc::new(Open),
        scopes: Arc::new(UnreadableScopes),
    };
    for tool in SUBAGENT_TOOLS {
        assert!(
            matches!(
                unreadable.check(session, tool, &args).await,
                NativeToolVerdict::Refuse(_)
            ),
            "unreadable scope must fail closed for {tool}"
        );
    }
    // Unscoped session forwards cleanly to inner gate.
    let unscoped_gate = gate(None);
    for tool in SUBAGENT_TOOLS {
        assert_eq!(
            unscoped_gate.check(session, tool, &args).await,
            NativeToolVerdict::Run,
            "unscoped session should pass {tool} to inner gate"
        );
    }
}

/// An SDK operation's path with every parameter filled in.
fn concrete(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if segment.starts_with('{') {
                "x"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// A routine's dry run reads anything the SDK reads, POST reads included,
/// and is refused every SDK write.
#[test]
fn the_dry_run_scope_is_every_sdk_read_and_no_write() {
    let scope = SessionScope::DryRun;
    for (key, operation) in code_execution_core::operations() {
        assert_eq!(
            scope.allows(&operation.method, &concrete(&operation.path)),
            !operation.write,
            "{key} ({} {})",
            operation.method,
            operation.path
        );
    }
}

/// The scope's list of POST reads covers every read the SDK sends as a POST,
/// and the only writes it lets a generation session make are its own tools
/// and creating an email draft.
#[test]
fn the_generation_scope_matches_the_sdk_catalog() {
    let intended = [
        "scheduled-action.addSuggestion",
        "scheduled-action.nameSuggestionTopic",
        "scheduled-action.rewriteSuggestion",
        "scheduled-action.retireSuggestion",
        "scheduled-action.attachSuggestionDraft",
        "scheduled-action.suggestRoutine",
        "scheduled-action.retireRoutineSuggestion",
        "email.createDraft",
        "cognition.structuredCompletion",
    ];
    let scope = SessionScope::Generation;
    for (key, operation) in code_execution_core::operations() {
        let allowed = scope.allows(&operation.method, &concrete(&operation.path));
        if !operation.write {
            assert!(
                allowed,
                "the read {key} ({} {}) is refused",
                operation.method, operation.path
            );
        } else {
            assert_eq!(
                allowed,
                intended.contains(&key.as_str()),
                "{key} ({} {})",
                operation.method,
                operation.path
            );
        }
    }
}

/// A run that sends nothing is refused every SDK write that reaches someone
/// else. Any write whose name or path looks like one is either refused or
/// listed here as reviewed, so a new one is classified before it ships.
#[test]
fn a_run_that_sends_nothing_is_refused_every_send_in_the_sdk() {
    // Send-looking writes that reach nobody else.
    let reviewed = [
        "auth.generateEmailLink",
        "auth.deleteTeamInviteLink",
        "auth.deleteTeamInviteHandler",
        "auth.rejectInvitation",
        "auth.revokeGtmInviteLink",
        "auth.redeemGtmInviteLink",
        "auth.joinTeamByInviteLink",
        "auth.toggleTeamNonAdminInvites",
        "auth.postProfilePictures",
        // Its route refuses a scoped session tools.
        "cognition.sendChatMessage",
        // Stopping a chat's stream reaches nobody and starts nothing.
        "cognition.stopChatStream",
        // Translation returns display text without sending a message.
        "cognition.translateMessage",
        "email.createDraft",
        "email.draftReply",
        "email.deleteDraft",
        "email.deleteScheduledDraft",
        // Cancelling the caller's queued mail stops a send.
        "email.cancelAgentMailboxQueuedSend",
        "email.recoverDraftTransfer",
        "email.addDraftAttachment",
        "email.removeDraftAttachment",
        "email.completeDraftAttachment",
        "email.addForwardedAttachment",
        "email.removeForwardedAttachment",
        "email.resolveMessageOperation",
        "email.addRemoveLabel",
        "email.threadSeen",
        "notification.unsubscribeEmail",
        "notification.unsubscribeItem",
        "notification.unsubscribeItems",
        "notification.unsubscribeAll",
        // A user's own notification settings for one channel reach nobody.
        "notification.updateChannelNotificationSettings",
        "notification.resetChannelNotificationSettings",
        "scheduled-action.dismissRoutineSuggestion",
        "scheduled-action.retireRoutineSuggestion",
        "scheduled-action.suggestRoutine",
        "scheduled-action.draftRoutine",
        "scheduled-action.startRoutineDraftJob",
        "scheduled-action.discardRoutineDraftJob",
        "scheduled-action.deleteScheduledAction",
        // Detaching only moves the owner's own sub-routine to their list.
        "scheduled-action.detachScheduledAction",
        // Stopping ends the owner's own run in progress; it starts nothing.
        "scheduled-action.stopScheduledActionRun",
        // A routine's icon and color show only in its owner's lists.
        "scheduled-action.setScheduledActionAppearance",
        "scheduled-action.unshareScheduledActionTemplate",
        "storage.deleteEntityMention",
        "storage.entityMessageDeleteMessage",
        "storage.entityMessageDeleteThread",
        "storage.deleteChannelLabel",
        "storage.createChannelLabel",
        "storage.renameChannelLabel",
        "storage.setChannelLabel",
        "storage.cancelChannelAccessRequest",
        "storage.deleteWebhook",
        "storage.deleteDatabaseWebhook",
        "storage.patchWebhook",
        "storage.externalChatRead",
        "storage.externalChatUpload",
        "storage.externalChatRemove",
        "storage.removeBotFromChannelByBot",
        "storage.deleteCallRecord",
        "storage.editCallRecord",
        "storage.editCallTranscript",
        "storage.meetingCancelPreparation",
        "storage.meetingPrepare",
        "storage.setEmailFollowup",
        "calendar.getBookingInsights",
        "email.addRemoveThreadLabel",
        "email.archiveThread",
        "email.archiveThreads",
        "email.blockSender",
        "email.unblockSender",
        "email.cancelBackfillGmail",
        "email.copyThreadCalendarInvitation",
        "email.createLabel",
        "email.deleteLabel",
        "email.renameLabel",
        "email.upsertEmailFilter",
        "email.deleteEmailFilter",
        "email.deleteLink",
        "email.disableLinkCalendar",
        "email.disableSync",
        "email.healthCheckLinks",
        "email.initUser",
        "email.patchSettings",
        "email.putDraftReplySettings",
        // Reads Gmail's labels again for the inboxes the caller owns or manages.
        "email.refreshLabels",
        // Owner-only folder preferences, like sync/settings above; no mail is sent.
        "email.updateImapMailboxSettings",
        "email.resyncLink",
        "email.updateThreadProject",
        "email.updateThreadState",
        // Registers only the caller's expected mail; no mail or channel content is shared.
        "email.expectAgentMailboxMail",
        "storage.setCrmContactEmail",
        "storage.addCrmContactEmail",
        "storage.removeCrmContactEmail",
        // Cancelling an owner-only count preview changes no contribution.
        "storage.cancelCrmEmailRulePreview",
        // Deleting a message in a call's guest chat, like a channel message.
        "storage.guestCallChatDeleteMessage",
        "storage.setEmailSync",
        // Channel sections only arrange the person's own sidebar.
        "storage.createChannelSection",
        "storage.deleteChannelSection",
        "storage.previewChannelSection",
        "storage.setChannelSection",
        "storage.updateChannelSection",
        "scheduled-action.attachSuggestionDraft",
        // Reads and inference sent as POST.
        "agent-harness.agentSessionsForPullRequest",
        "agent-harness.agentSessionsForPullRequests",
        "agent-harness.chooseAgentMode",
        "agent-harness.classify",
        "agent-harness.extract",
        "agent-harness.discoverAgentCapabilitiesHandler",
        "agent-harness.discoverConnectedApps",
        "agent-harness.loadAgentModelsHandler",
        // Changes to a session the run can edit, like edits to a shared
        // document: presenting a review or view, opening it in the person's
        // app, and its name, links and settings. None of them runs a
        // session, and deciding a review is refused.
        "agent-harness.createSessionReview",
        "agent-harness.openInApp",
        "agent-harness.presentSessionView",
        "agent-harness.deleteAgentSession",
        "agent-harness.linkAgentSessionPullRequest",
        "agent-harness.linkAgentSessionTask",
        "agent-harness.putAgentSessionAutoArchive",
        "agent-harness.putAgentSessionSandboxSize",
        "agent-harness.refreshAgentSessionChanges",
        "agent-harness.removeQueuedAction",
        "agent-harness.renameAgentSession",
        "agent-harness.setAgentSessionArchived",
        "agent-harness.unlinkAgentSessionPullRequest",
        // The person's own preferences.
        "agent-harness.putAgentAutoArchivePreferences",
        "agent-harness.putAgentCodingPreferences",
        "agent-harness.putAgentDefaults",
        "agent-harness.putAgentSandboxSize",
        // An agent teammate saying when its own computer must be awake, and
        // which of its own server events it has handled.
        "agent-harness.setAgentNextWake",
        "agent-harness.ackTeammateEvents",
        // The person's own call recording settings, which the route refuses
        // to every program anyway.
        "storage.setCallRecordingSettings",
        // Stopping a call's recording captures less; the route refuses every
        // program anyway.
        "storage.stopCallRecording",
        // Rejecting a pending tool call runs nothing; running or rewriting
        // one is refused.
        "cognition.rejectToolCall",
        // Finishing a connection the person started with the connector
        // (its consent redirect); nothing is sent.
        "cognition.finishConnectorCallback",
        // Withdrawing the person's own request, like a channel's.
        "storage.accessRequestsCancel",
        // Unauthenticated: a credential adds nothing.
        "storage.claimHarnessPairing",
        "storage.createHarnessPairing",
        // Document tokens for the editing worker, whose routes edit
        // documents, which a run that sends nothing may do.
        "storage.getDocumentPermissionsToken",
        "storage.validateDocumentPermissionsToken",
    ];
    let looks_like_a_send = |key: &str, path: &str| {
        let text = format!("{key} {path}").to_lowercase();
        [
            "send",
            "message",
            "share",
            "invite",
            "mention",
            "guest",
            "rsvp",
            "webhook",
            "forward",
            "post",
            "comment",
            "calls",
            "dm",
            "booking",
            "meeting",
            "/call",
            "scheduled-actions",
            "/events",
            "external-chats",
            "agent-conversations",
            "participants",
            "join",
            "leave",
            "channel",
            "notice",
            "referral",
            "welcome",
            "draft",
            "email",
            "permissions",
            "access",
            "/agents",
            "/bots",
            "agent-sessions",
            "harness",
            "/tool",
            "/web/",
        ]
        .iter()
        .any(|word| text.contains(word))
    };
    let scope = SessionScope::NoSend;
    let operations = code_execution_core::operations();
    // A reviewed entry names an operation the scope still allows, so a
    // renamed or newly refused one doesn't linger.
    let stale: Vec<&str> = reviewed
        .iter()
        .copied()
        .filter(|key| {
            operations.get(*key).is_none_or(|operation| {
                !scope.allows(&operation.method, &concrete(&operation.path))
            })
        })
        .collect();
    assert!(stale.is_empty(), "stale reviewed entries: {stale:#?}");
    let mut unclassified = Vec::new();
    for (key, operation) in operations {
        if !operation.write || !looks_like_a_send(key, &operation.path) {
            continue;
        }
        let refused = !scope.allows(&operation.method, &concrete(&operation.path));
        if !refused && !reviewed.contains(&key.as_str()) {
            unclassified.push(format!("{key} {} {}", operation.method, operation.path));
        }
    }
    assert!(unclassified.is_empty(), "unclassified: {unclassified:#?}");
}

/// A run that sends nothing starts no work that runs with the person's full
/// access: no agent session, session control or queued prompt, tool
/// approval, review decision, session share, chat tool call, or agent or
/// bot, which acts later.
#[test]
fn a_run_that_sends_nothing_starts_no_work_with_the_persons_access() {
    let operations = code_execution_core::operations();
    for key in [
        "agent-harness.createAgentSession",
        "agent-harness.controlAgentSession",
        "agent-harness.editQueuedAction",
        "agent-harness.steerQueuedAction",
        "agent-harness.answerAgentSessionToolApproval",
        "agent-harness.decideSessionReview",
        "agent-harness.updateAgentSessionPermissions",
        "agent-harness.startFreshAgentConversation",
        "agent-harness.retryAgentConversationTurn",
        "agent-harness.warmAgentSessionHandler",
        "agent-harness.reportAgentSessionAppConnected",
        "cognition.callTool",
        "storage.createAgent",
        "storage.updateAgent",
        "storage.patchAgent",
        "storage.createBot",
        "storage.patchBot",
    ] {
        let operation = operations
            .get(key)
            .unwrap_or_else(|| panic!("{key} is not in the SDK"));
        assert!(
            !SessionScope::NoSend.allows(&operation.method, &concrete(&operation.path)),
            "{key} ({} {})",
            operation.method,
            operation.path
        );
    }
}

/// A run that sends nothing, and a page at "Can use", may set a company's
/// logo from an image it uploaded or reset it, so the logo route stays inside
/// both by path. Importing one from a URL has the server fetch that URL, which
/// carries data to a host the run chooses: no scope may, and the CRM service
/// refuses the `public_url` source to any scope (`crm_core`'s
/// `a_scoped_run_imports_no_logo_from_a_url`), since a path can't tell.
#[test]
fn a_scoped_run_sets_company_logos_only_from_uploads() {
    let operation = code_execution_core::operations()
        .get("storage.setCrmCompanyLogo")
        .expect("storage.setCrmCompanyLogo is not in the SDK");
    let path = concrete(&operation.path);
    for scope in [SessionScope::NoSend, SessionScope::ArtifactUse] {
        assert!(scope.allows(&operation.method, &path), "{scope:?}");
    }
    for scope in [
        SessionScope::Generation,
        SessionScope::NoSend,
        SessionScope::DryRun,
        SessionScope::ArtifactView,
        SessionScope::ArtifactUse,
    ] {
        assert!(!scope.allows_url_fetches(), "{scope:?}");
    }
}

/// How a host's service holds a scoped session's credential to its scope.
enum ScopeEnforcement {
    /// `agent_correlation_inbound::propagate`: the scope stored with the
    /// correlation and the one the credential signs.
    Propagate,
    /// `agent_correlation_inbound::enforce_signed_scope`: the signed scope
    /// alone, for a service with no database.
    SignedScope,
    /// The service accepts no Macro API token, so the credential grants
    /// nothing there.
    NoMacroCredential,
    /// `agent_correlation_inbound::refuse_signed_scopes`: the service
    /// fetches whatever its caller names, so it refuses every credential that
    /// signs a scope and only an unscoped session reaches it.
    RefusesScopes,
}

/// Decided per host when it is added.
fn enforcement(host: SdkHost) -> ScopeEnforcement {
    match host {
        SdkHost::Storage
        | SdkHost::Search
        | SdkHost::Properties
        | SdkHost::Auth
        | SdkHost::AgentHarness
        | SdkHost::Email
        | SdkHost::Calendar
        | SdkHost::Cognition
        | SdkHost::Notification
        | SdkHost::ScheduledAction
        | SdkHost::Connection
        | SdkHost::Contacts => ScopeEnforcement::Propagate,
        // The static file service and the CDN in front of it.
        SdkHost::StaticFiles | SdkHost::StaticContent => ScopeEnforcement::SignedScope,
        // CloudFront serves document content only to URLs the storage service
        // signs; the editing worker accepts only document tokens the storage
        // service mints with a POST a generation session can't make, and its
        // routes edit documents, which a run that sends nothing may do.
        SdkHost::DocumentContent | SdkHost::EditingWorker => ScopeEnforcement::NoMacroCredential,
        // Unfurl fetches the URL its caller names, which carries whatever the
        // caller puts in it.
        SdkHost::Unfurl => ScopeEnforcement::RefusesScopes,
    }
}

/// Every host the SDK can reach, including the ones it falls back to when
/// code mode passes none, is one code mode knows, and its service holds a
/// scoped session's credential to its scope: it checks the scope on a path
/// the scope understands, refuses every scoped credential, or accepts no
/// Macro credential and the SDK calls nothing there outside either scope.
#[test]
fn every_sdk_host_holds_a_scoped_credential_to_its_scope() {
    use std::str::FromStr;
    let host = |name: &str| {
        SdkHost::from_str(name).unwrap_or_else(|_| {
            panic!("the SDK reaches {name}, which code mode doesn't know: add it to SdkHost")
        })
    };
    type Hosts = std::collections::BTreeMap<String, String>;
    let environments: std::collections::BTreeMap<String, Hosts> =
        serde_json::from_str(code_mode_assets::HOSTS).unwrap();
    assert_eq!(
        environments.keys().collect::<Vec<_>>(),
        ["dev", "local", "prod"]
    );
    for (environment, sdk) in &environments {
        assert!(sdk.contains_key("static-files"), "{environment}: {sdk:?}");
        for (name, url) in sdk {
            let path = url::Url::parse(url)
                .unwrap()
                .path()
                .trim_end_matches('/')
                .to_owned();
            match enforcement(host(name)) {
                ScopeEnforcement::Propagate | ScopeEnforcement::SignedScope => assert!(
                    agent_attribution::scope::matches(
                        &format!("{path}/suggestions"),
                        "/suggestions"
                    ),
                    "{environment} {name} ({url}) serves under a prefix the scope doesn't strip"
                ),
                ScopeEnforcement::NoMacroCredential | ScopeEnforcement::RefusesScopes => {}
            }
        }
    }
    for (key, operation) in code_execution_core::operations() {
        let (service, _) = key.split_once('.').unwrap();
        if let ScopeEnforcement::NoMacroCredential = enforcement(host(service)) {
            for scope in [
                SessionScope::Generation,
                SessionScope::NoSend,
                SessionScope::DryRun,
                SessionScope::ArtifactView,
                SessionScope::ArtifactUse,
            ] {
                assert!(
                    scope.allows(&operation.method, &concrete(&operation.path)),
                    "{key} ({} {}) is outside {scope:?} on a host that can't refuse it",
                    operation.method,
                    operation.path
                );
            }
        }
    }
}

/// An artifact's page at "Can view" may call exactly the SDK operations a
/// dry run may, and at "Can use" exactly those a run that sends nothing may,
/// less the deletes that can't be undone and changes to the team's members.
#[test]
fn the_artifact_scopes_start_from_the_background_scopes_over_the_sdk_catalog() {
    for (key, operation) in code_execution_core::operations() {
        let path = concrete(&operation.path);
        let method = operation.method.as_str();
        assert_eq!(
            SessionScope::ArtifactView.allows(method, &path),
            SessionScope::DryRun.allows(method, &path),
            "{key} ({method} {path})"
        );
        let refused_to_pages = SessionScope::permanent_deletes()
            .iter()
            .chain(SessionScope::team_membership_changes())
            .chain(SessionScope::artifact_code_changes())
            .any(|(listed, template)| {
                *listed == method && agent_attribution::scope::matches(&path, template)
            });
        assert_eq!(
            SessionScope::ArtifactUse.allows(method, &path),
            SessionScope::NoSend.allows(method, &path) && !refused_to_pages,
            "{key} ({method} {path})"
        );
    }
}

/// A page at "Can use" moves things to the trash but deletes nothing for
/// good. Every SDK write that deletes or removes something is refused it or
/// listed here as reviewed, so a new one is classified before it ships, and
/// every listed delete is one the SDK makes.
#[test]
fn an_artifact_page_deletes_nothing_for_good() {
    // Deletes and removals a page may make: they go to the trash, undo
    // something, or only rearrange the person's own view, links and settings.
    let reviewed = [
        // To the trash, where the person can restore it, and back.
        "storage.deleteDocument",
        "storage.deleteProjectHandler",
        "cognition.deleteChat",
        "storage.revertDeleteDocument",
        "storage.revertDeleteProject",
        "cognition.revertDeleteChat",
        // Rows and values, which "Can use" changes: a pipeline's entries
        // (the companies and contacts stay), a property's value, a label on
        // a message, a contact's email, role or company, an anchor in a
        // document, a draft's attachment.
        "storage.removeCrmPipelineEntries",
        "storage.removeCrmCompanyDomain",
        "storage.removeCrmContactEmail",
        "storage.removeCrmContactRole",
        "storage.unlinkCrmContactCompany",
        "storage.deleteAnchor",
        "properties.deleteEntityProperty",
        "properties.removeEntityPropertyOption",
        "email.addRemoveLabel",
        "email.addRemoveThreadLabel",
        "email.removeDraftAttachment",
        "email.removeForwardedAttachment",
        // The person's own arrangement: favorites, pins, history, sidebar
        // labels and sections, notifications, mentions, saved positions,
        // email labels and filters, and a password's favorite mark.
        "storage.removeFavoriteByEntity",
        "storage.removePinHandler",
        "storage.deleteHistoryHandler",
        "storage.deleteChannelLabel",
        "storage.deleteChannelSection",
        "storage.deleteEntityMention",
        "storage.deleteUserDocumentViewLocation",
        "storage.passwordsRemoveFavorite",
        "notification.deleteUserNotificationV2",
        "notification.bulkDeleteUserNotificationsV2",
        "email.deleteLabel",
        "email.deleteEmailFilter",
        // Undoing or cancelling something not yet done: a scheduled send, a
        // queued prompt, the person's own access request, a pairing, a
        // login, a preview, a meeting's preparation, a replacement, an
        // import, a routine draft, a teammate mailbox's queued send.
        // Invitations and join
        // links reach other people and are refused
        // (`TEAM_MEMBERSHIP_CHANGES`).
        "email.deleteScheduledDraft",
        "agent-harness.removeQueuedAction",
        "storage.accessRequestsCancel",
        "storage.cancelChannelAccessRequest",
        "storage.whatsappCancelPairing",
        "auth.cancelCodexLogin",
        "storage.cancelCrmEmailRulePreview",
        "storage.meetingCancelPreparation",
        "calendar.discardCalendarReplacement",
        "cognition.declineImportEntity",
        "scheduled-action.discardRoutineDraftJob",
        "email.cancelAgentMailboxQueuedSend",
        // Links and settings the person can set again: a session's links,
        // inbox sync and calendar, notification subscriptions, a blocked
        // domain, a template's sharing, a contact's LinkedIn profile, the
        // hosts an agent pinned for a password, and webhooks, whose removal
        // stops data going out.
        "agent-harness.unlinkAgentSessionPullRequest",
        "storage.removeCrmContactLinkedin",
        "storage.passwordsClearCredentialUse",
        "email.cancelBackfillGmail",
        "email.disableSync",
        "email.disableLinkCalendar",
        "notification.removeUnsubscribeAll",
        "notification.removeUnsubscribeItem",
        "notification.removeUnsubscribeItems",
        "notification.resetChannelNotificationSettings",
        "storage.unblockCrmDomain",
        "scheduled-action.unshareScheduledActionTemplate",
        "storage.deleteDatabaseWebhook",
        "storage.deleteWebhook",
        // A bot leaving a channel; a page's credential is no bot's.
        "storage.removeBotFromChannelByBot",
        // Refused by their routes to every scoped credential
        // (`AccountHolderOrInternal`).
        "auth.deleteGithubLink",
        "cognition.removeManagedConnector",
        "storage.deleteUserApiKey",
        "storage.revokeAccountManagerGrant",
    ];
    // Static files' deletes, which code mode's catalog leaves out;
    // `static_file_service`'s tests hold a page to them.
    let outside_the_catalog = [
        ("DELETE", "/api/file/{id}"),
        ("POST", "/api/file/bulk-delete"),
    ];
    let operations = code_execution_core::operations();
    let scope = SessionScope::ArtifactUse;
    let missing: Vec<String> = SessionScope::permanent_deletes()
        .iter()
        .filter(|delete| !outside_the_catalog.contains(delete))
        .filter(|(method, template)| {
            !operations.values().any(|operation| {
                operation.method == *method
                    && agent_attribution::scope::matches(&concrete(&operation.path), template)
            })
        })
        .map(|(method, template)| format!("{method} {template}"))
        .collect();
    assert!(missing.is_empty(), "not in the SDK: {missing:#?}");
    let stale: Vec<&str> = reviewed
        .iter()
        .copied()
        .filter(|key| {
            operations.get(*key).is_none_or(|operation| {
                !scope.allows(&operation.method, &concrete(&operation.path))
            })
        })
        .collect();
    assert!(stale.is_empty(), "stale reviewed entries: {stale:#?}");
    let looks_like_a_delete = |key: &str, method: &str, path: &str| {
        let text = format!("{key} {path}").to_lowercase();
        method == "DELETE"
            || ["delete", "remove", "purge", "permanent", "destroy", "erase"]
                .iter()
                .any(|word| text.contains(word))
    };
    let mut unclassified = Vec::new();
    for (key, operation) in operations {
        if !operation.write || !looks_like_a_delete(key, &operation.method, &operation.path) {
            continue;
        }
        let allowed = scope.allows(&operation.method, &concrete(&operation.path));
        if allowed && !reviewed.contains(&key.as_str()) {
            unclassified.push(format!("{key} {} {}", operation.method, operation.path));
        }
    }
    assert!(unclassified.is_empty(), "unclassified: {unclassified:#?}");
}

const PRIVATE: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const PUBLIC: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);

/// Session and public MCP runs sign the scope they store with the
/// correlation, so services with no database hold the run to it too.
#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_run_signs_its_sessions_scope_into_its_credential(pool: sqlx::PgPool) {
    use macro_auth::middleware::decode_jwt::{JwtToken, JwtValidationArgs, handler};
    sqlx::raw_sql(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ('00000000-0000-4000-8000-000000000001', 'owner@example.com', 'owner@example.com', 'stripe_owner');
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ('macro|owner@example.com', 'owner@example.com', '00000000-0000-4000-8000-000000000001');
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../../crates/ai/code_mode/agent_code_mode/outbound/src/postgres/test/sessions.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let session = test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::Uuid::from_u128(
        1,
    )));
    let owner = session.owner_user().unwrap().clone();
    // The agent the fixture's session runs, which a correlation must name.
    let agent = bot_id::BotId::new_from_uuid(macro_uuid::Uuid::from_u128(0xa9e7));
    let identity = ExecutionIdentity {
        execution: agent_code_mode_core::ExecutionId::mint(),
        acting_as: ai_toolset::actor::ToolActor::Owner,
        session: session.id,
        conversation: session.conversation_id(),
        agent_id: agent,
        owner: owner.clone(),
        turn: macro_uuid::Uuid::from_u128(1),
    };
    let signed = |token: &str| match handler(
        &JwtValidationArgs::testing_macro_token("fixture", PUBLIC),
        token,
    )
    .unwrap()
    {
        JwtToken::MacroApiToken(token) => {
            assert!(token.agent_correlation_id.is_some());
            (token.agent_scope, token.permission_gated == Some(true))
        }
        JwtToken::MacroAccessToken(_) => panic!("a code-mode credential is a Macro API token"),
    };
    for (scope, name) in [
        (Some(SessionScope::Generation), Some("generation")),
        (Some(SessionScope::NoSend), Some("no_send")),
        (None, None),
    ] {
        let credentials = RunCredentials {
            egress: EgressRollout::new(None),
            signer: MacroApiTokenSigner::new(pool.clone(), "fixture", PRIVATE),
            correlations: agent_correlation_outbound::PgCorrelationRepository(pool.clone()),
            gate: Arc::new(Gate {
                verdict: NativeToolVerdict::RunAs(owner.clone()),
                calls: AtomicUsize::new(0),
            }),
            endpoints: SdkEndpoints::default(),
            scopes: Arc::new(Scopes(scope)),
        };
        let actor = credentials
            .approve(&identity, "fixture", CancellationToken::new())
            .await
            .unwrap();
        let run = credentials
            .issue(&identity, actor, true, CancellationToken::new())
            .await
            .unwrap();
        let (signed_scope, gated) = signed(&run.environment.token);
        assert_eq!(signed_scope.as_deref(), name, "session run {scope:?}");
        // A run the permission gate let through says so in its credential.
        assert!(gated, "session run {scope:?}");
        let run = UserRunCredentials {
            egress: EgressRollout::new(None),
            signer: MacroApiTokenSigner::new(pool.clone(), "fixture", PRIVATE),
            correlations: agent_correlation_outbound::PgCorrelationRepository(pool.clone()),
            endpoints: SdkEndpoints::default(),
            scopes: Arc::new(Scopes(scope)),
        }
        .issue(
            &owner,
            &ai_toolset::ToolCaller::Agent(agent),
            Some(session.id.as_uuid()),
            false,
        )
        .await
        .unwrap();
        let (signed_scope, gated) = signed(&run.token);
        assert_eq!(signed_scope.as_deref(), name, "MCP run {scope:?}");
        assert!(!gated, "MCP run {scope:?}");
    }
}

/// Runs go through the forwarder only where the egress flag is on for the
/// user they act as; with no flag client, the flag off, or the flags
/// unreadable, they go directly.
#[tokio::test]
async fn the_egress_flag_fails_closed_to_direct() {
    use code_execution_core::Egress;
    use {
        feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
        feature_flags_core::fake::FakeFeatureFlags,
    };
    let user = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let flags = |result: Result<FlagSnapshot, String>| {
        let mut flags = FakeFeatureFlags::default();
        flags.set(user.clone(), result);
        EgressRollout::new(Some(flags))
    };
    let flag =
        |on: bool| FlagSnapshot::new([(EGRESS_PROXY_FLAG.to_string(), FlagValue::Boolean(on))]);
    assert_eq!(flags(Ok(flag(true))).egress(&user).await, Egress::Proxied);
    assert_eq!(flags(Ok(flag(false))).egress(&user).await, Egress::Direct);
    assert_eq!(
        flags(Err("PostHog is down".into())).egress(&user).await,
        Egress::Direct
    );
    assert_eq!(
        EgressRollout::<FakeFeatureFlags>::new(None)
            .egress(&user)
            .await,
        Egress::Direct
    );
}

/// The scope can't be read.
struct UnreadableScopes;

#[async_trait]
impl SessionScopes for UnreadableScopes {
    async fn scope(&self, _: uuid::Uuid) -> Result<Option<SessionScope>, rootcause::Report> {
        Err(rootcause::report!("database unavailable"))
    }
}

/// A scoped session calls no connected app's tool directly, read or write:
/// the egress proxy that carries the call doesn't know the scope. A session
/// with no scope is left to the proxy, and one whose scope can't be read
/// calls nothing.
#[tokio::test]
async fn a_scoped_session_calls_no_connected_apps_tool_directly() {
    let session = AgentSessionId::new();
    for scope in [SessionScope::NoSend, SessionScope::Generation] {
        let gate = ScopedToolGate {
            inner: Arc::new(Open),
            scopes: Arc::new(Scopes(Some(scope))),
        };
        for tool in ["mcp__slack__send_message", "mcp__linear__list_issues"] {
            assert!(
                gate.refuse_remote_mcp(session, tool).await.is_some(),
                "{scope:?} {tool}"
            );
        }
    }
    let unscoped = ScopedToolGate {
        inner: Arc::new(Open),
        scopes: Arc::new(Scopes(None)),
    };
    assert_eq!(
        unscoped
            .refuse_remote_mcp(session, "mcp__slack__send_message")
            .await,
        None
    );
    let unreadable = ScopedToolGate {
        inner: Arc::new(Open),
        scopes: Arc::new(UnreadableScopes),
    };
    assert!(
        unreadable
            .refuse_remote_mcp(session, "mcp__slack__send_message")
            .await
            .is_some()
    );
}

/// A user's egress is read once and reused: runs inside the cache's life
/// don't ask PostHog again, and a failed read sends runs direct for a
/// shorter while before asking again.
#[tokio::test(start_paused = true)]
async fn the_egress_flag_is_read_once_per_user_for_a_while() {
    use code_execution_core::Egress;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use {feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue};

    /// Counts its loads; fails while `failing`.
    struct Counted {
        loads: Arc<AtomicUsize>,
        failing: Arc<std::sync::atomic::AtomicBool>,
    }

    impl feature_flags_core::FeatureFlags for Counted {
        async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
            self.loads.fetch_add(1, Ordering::SeqCst);
            if self.failing.load(Ordering::SeqCst) {
                return Err(rootcause::report!("PostHog is down"));
            }
            Ok(FlagSnapshot::new([(
                EGRESS_PROXY_FLAG.to_string(),
                FlagValue::Boolean(true),
            )]))
        }
    }

    let loads = Arc::new(AtomicUsize::new(0));
    let failing = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let rollout = EgressRollout::new(Some(Counted {
        loads: Arc::clone(&loads),
        failing: Arc::clone(&failing),
    }));
    let user = MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    let other = MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap();

    assert_eq!(rollout.egress(&user).await, Egress::Proxied);
    assert_eq!(rollout.egress(&user).await, Egress::Proxied);
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    // Another user is read on their own.
    assert_eq!(rollout.egress(&other).await, Egress::Proxied);
    assert_eq!(loads.load(Ordering::SeqCst), 2);
    // Past the cache's life, the flags are read again.
    tokio::time::advance(std::time::Duration::from_secs(61)).await;
    failing.store(true, Ordering::SeqCst);
    assert_eq!(rollout.egress(&user).await, Egress::Direct);
    assert_eq!(loads.load(Ordering::SeqCst), 3);
    // A failed read holds for a shorter while.
    assert_eq!(rollout.egress(&user).await, Egress::Direct);
    assert_eq!(loads.load(Ordering::SeqCst), 3);
    tokio::time::advance(std::time::Duration::from_secs(11)).await;
    failing.store(false, Ordering::SeqCst);
    assert_eq!(rollout.egress(&user).await, Egress::Proxied);
    assert_eq!(loads.load(Ordering::SeqCst), 4);
}

/// Answers every run with success, so a check is all that stands between a
/// program and success.
struct Accepts;

#[async_trait::async_trait]
impl code_execution_core::CodeRunner for Accepts {
    async fn run(
        &self,
        _job: code_execution_core::ExecutionJob,
        _events: &mut code_execution_core::EventSink,
        _cancellation: tokio_util::sync::CancellationToken,
    ) -> code_execution_core::Outcome {
        code_execution_core::Outcome::Succeeded {
            value: serde_json::Value::Null,
        }
    }
}

/// The suggestions session runs the brief's programs as written: each one,
/// put in the brief's program shape, type-checks against the current SDK.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn suggestions_brief_programs_type_check() {
    use code_execution_core::{
        EventKind, ExecuteRequest, ExecutionService, Limits, Outcome, RunEnvironment,
    };
    use {suggestions_core::model::GenerationTrigger, suggestions_core::prompt::brief};

    let root = tempfile::tempdir().unwrap();
    let binary = tokio::process::Command::new("which")
        .arg("deno")
        .output()
        .await
        .unwrap();
    assert!(binary.status.success(), "Deno 2.9.6 must be on PATH");
    let checker = code_execution_outbound::deno::check::DenoChecker::new(
        String::from_utf8(binary.stdout).unwrap().trim().into(),
        root.path().to_owned(),
        2,
        8,
        64 * 1024,
    )
    .await
    .unwrap();
    let service = ExecutionService::new(
        std::sync::Arc::new(Accepts),
        std::sync::Arc::new(checker),
        Limits::default(),
    )
    .unwrap();

    let text = brief(
        GenerationTrigger::Nightly,
        "UTC",
        chrono::Utc::now(),
        "",
        "a-model",
    );
    let blocks: Vec<&str> = text
        .split("```typescript\n")
        .skip(1)
        .map(|block| block.split("```").next().unwrap())
        .collect();
    let [shape, map, documents, suggest, draft, check] = blocks[..] else {
        panic!("expected the shape and five programs, got {}", blocks.len());
    };
    let marker =
        "  // the program's own lines go here and end with: return { data, reviews: [] };\n";
    assert!(shape.contains(marker));
    // What the brief leaves the session to fill in.
    let session_values = "const docId = '', threadId = '', channelId = '', callId = '', messageId = '', dedupKey = '', title = '', summary = '', prompt = '', subject = '', bodyText = '', reason = '', now = '', topicKey = '', name = '', oneFact = '';\nconst importance = 50;\nconst keys: string[] = [], topicKeys: string[] = [];\n";
    let programs = [
        map.to_owned(),
        documents.to_owned(),
        format!("{suggest}{draft}return {{ data: results, reviews: [] }};\n"),
        check.to_owned(),
    ];
    for program in programs {
        let source = shape.replace(marker, &format!("{session_values}{program}"));
        let mut handle = service
            .execute(
                ExecuteRequest {
                    source: source.clone(),
                    timeout_ms: 30_000,
                    module: None,
                    approved_methods: None,
                },
                RunEnvironment {
                    session_id: Some(uuid::Uuid::now_v7()),
                    execution_id: Some(uuid::Uuid::now_v7()),
                    ..RunEnvironment::default()
                },
            )
            .unwrap();
        let outcome = loop {
            match handle.events.recv().await.unwrap().kind {
                EventKind::Finished { outcome, .. } => break outcome,
                _ => continue,
            }
        };
        assert!(
            matches!(outcome, Outcome::Succeeded { .. }),
            "{source}\n{outcome:?}"
        );
    }
    service.shutdown().await;
}

/// Every SDK operation states what an account manager's grant needs to make
/// it, and every row of that catalog is an operation the SDK makes, so a new
/// endpoint is classified before it ships. Each operation's own path resolves
/// to its row: no other row (under a service prefix or a version) narrows it.
#[test]
fn every_sdk_operation_states_its_account_manager_scope() {
    let catalog = account_manager_scope::catalog();
    for (key, operation) in code_execution_core::operations() {
        let row = catalog.iter().find(|(method, path, _)| {
            *method == operation.method.as_str() && *path == operation.path.as_str()
        });
        let Some((_, _, requirement)) = row else {
            panic!(
                "{key} ({} {}) has no account manager scope: add it to \
                 crates/types/models/account_manager_scope/src/catalog.rs",
                operation.method, operation.path
            );
        };
        assert_eq!(
            account_manager_scope::requirement(&operation.method, &concrete(&operation.path)),
            *requirement,
            "{key} ({} {}) resolves to another row",
            operation.method,
            operation.path
        );
    }
    for (method, path, _) in catalog {
        assert!(
            code_execution_core::operations()
                .values()
                .any(|operation| operation.method == *method && operation.path == *path),
            "{method} {path} is in the account manager catalog but isn't an SDK operation"
        );
    }
}
