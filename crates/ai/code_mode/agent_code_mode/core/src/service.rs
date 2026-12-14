use std::sync::Arc;

use agent_session_core::model::{AgentSession, AgentSessionId};
use async_trait::async_trait;
use code_execution_core::{
    ContextShape, ExecuteRequest, Limits, MethodAudit, Outcome, ProgramExecutor,
};
use entity_access_core::models::{EntityAccessReceipt, EntityType, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

use super::*;

/// How long an approved program waits for an admission slot it gave back
/// while it was held.
const READMIT_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// How long resolving a turn's code-mode kind waits for the session's
/// active turn before resolving from the flag alone.
const TURN_READ_BOUND: std::time::Duration = std::time::Duration::from_millis(500);

/// What the agent hears when an approved program couldn't get a slot.
const APPROVED_BUT_BUSY: &str = "The person approved this program, but code execution stayed busy, so nothing ran. Send it again: an approval for this session still stands, and a one-time approval will be asked for again.";

/// Session-bound execution and reads. Inbound adapters supply authenticated facts.
#[async_trait]
pub trait SessionCodeMode: CodeModeKinds {
    /// Execute as the selected account, bound to the originating prompt's turn.
    async fn execute(
        &self,
        session: &AgentSession,
        execution: ExecutionId,
        acting_as: ai_toolset::actor::ToolActor,
        turn: macro_uuid::Uuid,
        request: ProgramRequest,
        cancel: CancellationToken,
    ) -> Result<ExecutionReceipt, CodeModeError>;
    /// Read a record under the session capability minted by entity access.
    async fn read(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        execution: ExecutionId,
    ) -> Result<ExecutionRecord, CodeModeError>;
}

struct Inner {
    executor: Option<Arc<dyn ProgramExecutor>>,
    credentials: Arc<dyn ExecutionCredentials>,
    store: Arc<dyn ExecutionStore>,
    turns: Arc<dyn ExecutionTurns>,
    images: Arc<dyn ModelImages>,
    admission: Arc<Semaphore>,
    /// The owner's `enable-agent-permissions` flag.
    rollout: Arc<dyn OwnerRollout>,
    /// The permission gate; absent until its parts are wired, when a
    /// permissions turn's programs are refused.
    gate: Option<Arc<PermissionGate>>,
    /// Sessions that keep TypeScript whatever the owner's flag.
    typescript_sessions: Arc<dyn TypeScriptSessions>,
    /// Each recent turn's code-mode kind, as it was first resolved.
    kinds: std::sync::Mutex<super::kinds::TurnKinds>,
}

/// Code-mode policy over interchangeable execution, credential, and storage capabilities.
#[derive(Clone)]
pub struct CodeModeService(Arc<Inner>);

impl CodeModeService {
    /// Bind the authenticated runtime and a bounded admission budget once at startup.
    pub fn new(
        executor: Option<Arc<dyn ProgramExecutor>>,
        credentials: Arc<dyn ExecutionCredentials>,
        store: Arc<dyn ExecutionStore>,
        turns: Arc<dyn ExecutionTurns>,
        images: Arc<dyn ModelImages>,
    ) -> Self {
        let limits = Limits::default();
        Self(Arc::new(Inner {
            executor,
            credentials,
            store,
            turns,
            images,
            admission: Arc::new(Semaphore::new(limits.max_running + limits.max_queued)),
            rollout: Arc::new(RolloutOff),
            gate: None,
            typescript_sessions: Arc::new(NoTypeScriptSessions),
            kinds: std::sync::Mutex::default(),
        }))
    }

    /// Resolve each turn's kind from `rollout` (the owner's
    /// `enable-agent-permissions` flag) and check permissions programs with
    /// `gate`. Without this every turn is TypeScript; with the flag on and no
    /// gate, a permissions turn's programs are refused and nothing runs.
    #[must_use]
    pub fn with_permissions(
        self,
        rollout: Arc<dyn OwnerRollout>,
        gate: Option<Arc<PermissionGate>>,
    ) -> Self {
        Self(Arc::new(Inner {
            executor: self.0.executor.clone(),
            credentials: Arc::clone(&self.0.credentials),
            store: Arc::clone(&self.0.store),
            turns: Arc::clone(&self.0.turns),
            images: Arc::clone(&self.0.images),
            admission: Arc::clone(&self.0.admission),
            rollout,
            gate,
            typescript_sessions: Arc::clone(&self.0.typescript_sessions),
            kinds: std::sync::Mutex::default(),
        }))
    }

    /// Keep the sessions `sessions` names on TypeScript even for a flag-on
    /// owner (a suggestions generation's, whose brief is TypeScript).
    #[must_use]
    pub fn with_typescript_sessions(self, sessions: Arc<dyn TypeScriptSessions>) -> Self {
        Self(Arc::new(Inner {
            executor: self.0.executor.clone(),
            credentials: Arc::clone(&self.0.credentials),
            store: Arc::clone(&self.0.store),
            turns: Arc::clone(&self.0.turns),
            images: Arc::clone(&self.0.images),
            admission: Arc::clone(&self.0.admission),
            rollout: Arc::clone(&self.0.rollout),
            gate: self.0.gate.clone(),
            typescript_sessions: sessions,
            kinds: std::sync::Mutex::default(),
        }))
    }

    fn turn_kinds(&self) -> std::sync::MutexGuard<'_, super::kinds::TurnKinds> {
        self.0
            .kinds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Load the images a successful result returned, so the model sees them.
    /// Saved receipts load them again on a retry; records keep only the ids.
    #[tracing::instrument(name = "code_mode.result_images", skip_all, fields(agent_session_id = %session, execution_id = %receipt.execution_id, images = tracing::field::Empty, failed_image = tracing::field::Empty))]
    async fn attach_images(
        &self,
        session: AgentSessionId,
        acting_user: Option<&MacroUserIdStr<'static>>,
        receipt: &mut ExecutionReceipt,
    ) {
        let images = returned_images(receipt);
        tracing::Span::current().record("images", images.len());
        for image in images {
            let loaded = match acting_user {
                Some(owner) => self.0.images.load_png(&image.id, owner).await,
                None => Err(anyhow::anyhow!(
                    "no acting account to check the image owner against"
                )),
            };
            match loaded {
                Ok(pixels) => receipt.model_media.push(pixels),
                Err(error) => {
                    tracing::Span::current().record("failed_image", image.id.as_ref());
                    tracing::warn!(?error, "could not load a returned image");
                    receipt.model_media.clear();
                    receipt.error = Some(format!(
                        "main succeeded, but image {} could not be shown: return a PNG from the SDK, such as await canvas.render().",
                        image.id.as_ref()
                    ));
                    return;
                }
            }
        }
    }

    /// The module a program names: its own source, or the module an earlier
    /// execution of the same session ran with the revision's edits applied.
    /// Another session's execution reads as missing.
    async fn module(
        &self,
        session: AgentSessionId,
        program: Program,
    ) -> Result<String, CodeModeError> {
        match program {
            Program::Source(source) => Ok(source),
            Program::Sdk(program) => Ok(program.sdk),
            Program::Revision(revision) => {
                let earlier = match self.0.store.get(session, revision.execution_id).await {
                    Ok(record) => record,
                    Err(CodeModeError::NotFound) => {
                        return Err(CodeModeError::Invalid(format!(
                            "This session has no execution {} to revise; nothing ran. Send the whole program as source.",
                            revision.execution_id
                        )));
                    }
                    Err(error) => return Err(error),
                };
                revision.apply(&earlier.source)
            }
        }
    }

    async fn run(
        &self,
        mut identity: ExecutionIdentity,
        execution: ExecutionId,
        planned: Planned,
        permit: &mut Option<tokio::sync::OwnedSemaphorePermit>,
        cancel: CancellationToken,
    ) -> Result<(ExecutionReceipt, Option<MacroUserIdStr<'static>>), CodeModeError> {
        let mut record = ExecutionRecord {
            execution_id: execution,
            acting_as: Some(identity.acting_as),
            turn_id: Some(identity.turn),
            source: planned.source().to_owned(),
            module: planned.module().cloned(),
            permission: None,
            status: ExecutionStatus::Running,
            result: None,
            error: None,
            calls: Vec::new(),
            activity: Vec::new(),
            activity_truncated: false,
        };
        match self.0.store.create(identity.session, &record).await {
            Ok(()) => {}
            Err(CodeModeError::Duplicate) => {
                match self.0.store.get(identity.session, execution).await {
                    Ok(existing)
                        if existing.source == record.source
                            && existing.module == record.module
                            && existing.acting_as == Some(identity.acting_as)
                            && existing.turn_id == Some(identity.turn) =>
                    {
                        // A saved record keeps no account, only the owner choice.
                        let acting_user = (identity.acting_as
                            == ai_toolset::actor::ToolActor::Owner)
                            .then(|| identity.owner.clone());
                        return Ok((receipt(&existing), acting_user));
                    }
                    // Models reuse example UUIDs, so a taken ID is usually not a
                    // retry. Run under a fresh ID; the receipt reports it. Never
                    // read or reveal another session's record.
                    Ok(_) | Err(CodeModeError::NotFound) => {
                        let fresh = ExecutionId::mint();
                        tracing::Span::current()
                            .record("assigned_execution_id", tracing::field::display(fresh));
                        record.execution_id = fresh;
                        identity.execution = fresh;
                        self.0.store.create(identity.session, &record).await?;
                    }
                    Err(error) => return Err(error),
                }
            }
            Err(error) => return Err(error),
        }
        if !active_turn(&self.0, &identity).await || cancel.is_cancelled() {
            record.status = ExecutionStatus::Cancelled;
            record.error = Some("Execution cancelled before authorization.".into());
            self.0.store.save(identity.session, &record).await?;
            return Ok((receipt(&record), None));
        }
        let executor = self.0.executor.as_ref().ok_or(CodeModeError::Unavailable)?;
        // The permission gate's span: one per permissions program, never
        // with its code.
        let gate_span = match &planned {
            Planned::TypeScript(_) | Planned::UngatedSdk(_) => tracing::Span::none(),
            Planned::Permissions { .. } => tracing::info_span!(
                "agent_permissions.gate",
                execution_id = %identity.execution,
                methods = tracing::field::Empty,
                outcome = tracing::field::Empty,
                approval_id = tracing::field::Empty,
                audit_called = tracing::field::Empty,
                audit_unapproved = tracing::field::Empty,
                audit_unwatched = tracing::field::Empty,
            ),
        };
        // The analyzer's method set: what the run's backstop audits against.
        let mut approved = std::collections::BTreeSet::new();
        // A program with type errors, or one the permission gate refuses,
        // stops here, before the owner is asked to approve it or a
        // credential is minted for it.
        let mut asked = Vec::new();
        match &planned {
            Planned::TypeScript(request) | Planned::UngatedSdk(request) => {
                let shape = match &planned {
                    Planned::UngatedSdk(_) => SDK_PROGRAM,
                    _ => SESSION_PROGRAM,
                };
                if let Err(outcome) = executor.check_program(request, shape, cancel.clone()).await {
                    (record.status, record.result, record.error) =
                        settle_unrun(outcome, Reviews::Allowed);
                    self.0.store.save(identity.session, &record).await?;
                    return Ok((receipt(&record), None));
                }
            }
            Planned::Permissions {
                program,
                gate,
                timeout_ms,
            } => {
                let methods = match gate.analyze(program).await {
                    Ok(methods) => {
                        approved = methods.iter().cloned().collect();
                        methods
                    }
                    Err(stop) => {
                        return self.stop(&identity, record, &gate_span, Ok(stop)).await;
                    }
                };
                // Type-checked after the analyzer and before anyone is asked
                // or a credential is minted.
                if let Err(outcome) = executor
                    .check_program(&program.request(*timeout_ms), SDK_PROGRAM, cancel.clone())
                    .await
                {
                    gate_span.record("outcome", "type_errors");
                    (record.status, record.result, record.error) =
                        settle_unrun(outcome, Reviews::Allowed);
                    self.0.store.save(identity.session, &record).await?;
                    return Ok((receipt(&record), None));
                }
                match gate
                    .resolve(&identity, methods)
                    .instrument(gate_span.clone())
                    .await
                {
                    Ok(admitted) => {
                        gate_span.record("methods", admitted.methods);
                        asked = admitted.asked;
                    }
                    Err(stop) => return self.stop(&identity, record, &gate_span, stop).await,
                }
            }
        }
        let actor = match self
            .0
            .credentials
            .approve(&identity, &record.source, cancel.clone())
            .await
        {
            Ok(actor) => actor,
            Err(error) => {
                record.status = ExecutionStatus::Failed;
                record.error = Some(error.to_string());
                self.0.store.save(identity.session, &record).await?;
                return Err(error);
            }
        };
        if let Planned::Permissions { program, gate, .. } = &planned {
            if !asked.is_empty() {
                // A program waiting for its owner runs nothing: it gives its
                // admission slot back while it waits, so unanswered cards
                // never starve other sessions' code, and takes one again
                // once it may run.
                drop(permit.take());
                let held = gate
                    .hold(&identity, program, &asked, &cancel)
                    .instrument(gate_span.clone())
                    .await;
                if held.is_ok() {
                    // Approved: wait a little for a slot rather than lose the
                    // person's answer to a momentary rush.
                    let readmitted = tokio::select! {
                        biased;
                        () = cancel.cancelled() => None,
                        slot = tokio::time::timeout(
                            READMIT_WAIT,
                            Arc::clone(&self.0.admission).acquire_owned(),
                        ) => slot.ok().and_then(Result::ok),
                    };
                    match readmitted {
                        Some(readmitted) => *permit = Some(readmitted),
                        None => {
                            record.status = ExecutionStatus::Failed;
                            record.error = Some(APPROVED_BUT_BUSY.to_owned());
                            if let Ok((permission, _)) = &held {
                                record.permission = Some(permission.clone());
                            }
                            self.0.store.save(identity.session, &record).await?;
                            return Ok((receipt(&record), None));
                        }
                    }
                }
                match held {
                    Ok((permission, approval_id)) => {
                        if let Some(id) = approval_id {
                            gate_span.record("approval_id", id.as_str());
                        }
                        record.permission = Some(permission);
                    }
                    Err(stop) => return self.stop(&identity, record, &gate_span, stop).await,
                }
                // The turn it was asked in ended while it waited.
                if !active_turn(&self.0, &identity).await {
                    let stop = super::gate::turn_ended(identity.owner.email_str(), &asked);
                    return self.stop(&identity, record, &gate_span, Ok(stop)).await;
                }
            }
            gate_span.record(
                "outcome",
                if asked.is_empty() { "allowed" } else { "asked" },
            );
        }
        let IssuedRun {
            mut environment,
            acting_user,
        } = match self
            .0
            .credentials
            .issue(
                &identity,
                actor,
                matches!(planned, Planned::Permissions { .. }),
                cancel.clone(),
            )
            .await
        {
            Ok(issued) => issued,
            Err(error) => {
                record.status = ExecutionStatus::Failed;
                record.error = Some(error.to_string());
                self.0.store.save(identity.session, &record).await?;
                return Err(error);
            }
        };
        if !active_turn(&self.0, &identity).await || cancel.is_cancelled() {
            record.status = ExecutionStatus::Cancelled;
            record.error = Some("Execution cancelled before starting.".into());
            self.0.store.save(identity.session, &record).await?;
            return Ok((receipt(&record), None));
        }
        let (progress, mut updates) = tokio::sync::mpsc::channel(512);
        let ungated_sdk = matches!(planned, Planned::UngatedSdk(_));
        let mut execution: std::pin::Pin<
            Box<dyn Future<Output = (Outcome, Option<MethodAudit>)> + Send + '_>,
        > = match planned {
            Planned::TypeScript(request) | Planned::UngatedSdk(request) => {
                // Checked, should the run check it again, as what it is.
                environment.sdk_language = ungated_sdk;
                let cancel = cancel.clone();
                Box::pin(async move {
                    (
                        executor
                            .execute_program_with_progress(request, environment, cancel, progress)
                            .await,
                        None,
                    )
                })
            }
            Planned::Permissions {
                program,
                timeout_ms,
                gate,
            } => {
                let cancel = cancel.clone();
                Box::pin(async move {
                    gate.runner
                        .run(
                            &program,
                            &approved,
                            timeout_ms,
                            environment,
                            cancel,
                            progress,
                        )
                        .await
                })
            }
        };
        // Stateless MCP requests can outlive their HTTP caller. Check shared
        // turn state so Stop also cancels work handled by another replica.
        let watch_turn = async {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                if !active_turn(&self.0, &identity).await {
                    cancel.cancel();
                    break;
                }
            }
        };
        tokio::pin!(watch_turn);
        let mut save_tick = tokio::time::interval(std::time::Duration::from_millis(250));
        let mut dirty = false;
        let mut progress_open = true;
        let outcome = 'running: loop {
            tokio::select! {
                outcome = &mut execution => break outcome,
                () = &mut watch_turn => break execution.await,
                update = updates.recv(), if progress_open => {
                    if let Some(value) = update {
                        super::activity::observe(&mut record.activity, &mut record.activity_truncated, value);
                        dirty = true;
                    } else {
                        progress_open = false;
                    }
                }
                _ = save_tick.tick(), if dirty => {
                    // Keep polling execution and shared Stop while persisting advisory activity.
                    dirty = false;
                    let saved = tokio::select! {
                        outcome = &mut execution => break 'running outcome,
                        () = &mut watch_turn => break 'running execution.await,
                        saved = tokio::time::timeout(
                            std::time::Duration::from_millis(100),
                            self.0.store.save(identity.session, &record),
                        ) => saved,
                    };
                    if !matches!(saved, Ok(Ok(()))) {
                        tracing::warn!("could not save live code activity");
                    }
                }
            }
        };
        let (outcome, audit) = outcome;
        super::gate::record_audit(&gate_span, audit.as_ref());
        while let Ok(value) = updates.try_recv() {
            super::activity::observe(&mut record.activity, &mut record.activity_truncated, value);
        }
        super::activity::finish(&mut record.activity);
        let (status, result, error) = settle(outcome, Reviews::Allowed);
        record.status = status;
        record.result = result;
        record.error = error;
        self.0.store.save(identity.session, &record).await?;
        Ok((receipt(&record), Some(acting_user)))
    }

    /// Settle a program the gate stopped: a refusal is recorded as failed
    /// with the gate's error and permission; a failure to check is recorded
    /// and returned.
    async fn stop(
        &self,
        identity: &ExecutionIdentity,
        mut record: ExecutionRecord,
        span: &tracing::Span,
        stop: Result<super::gate::GateStop, CodeModeError>,
    ) -> Result<(ExecutionReceipt, Option<MacroUserIdStr<'static>>), CodeModeError> {
        record.status = ExecutionStatus::Failed;
        match stop {
            Ok(stop) => {
                span.record("outcome", stop.outcome);
                record.error = Some(stop.error);
                record.permission = stop.permission;
                self.0.store.save(identity.session, &record).await?;
                Ok((receipt(&record), None))
            }
            Err(error) => {
                span.record("outcome", "unavailable");
                record.error = Some(error.to_string());
                self.0.store.save(identity.session, &record).await?;
                Err(error)
            }
        }
    }
}

/// What an admitted execution runs.
enum Planned {
    /// A type-checked TypeScript module.
    TypeScript(ExecuteRequest),
    /// A TypeScript turn's `sdk` program with no module, from a client
    /// whose tool list predates the flag going off: checked and run as
    /// Macro's SDK language, ungated like any TypeScript turn's program.
    UngatedSdk(ExecuteRequest),
    /// A permissions program and the gate that checks it.
    Permissions {
        program: SdkProgram,
        timeout_ms: u64,
        gate: Arc<PermissionGate>,
    },
}

impl Planned {
    /// What the record keeps as its source: the module, or the `sdk`.
    fn source(&self) -> &str {
        match self {
            Self::TypeScript(request) | Self::UngatedSdk(request) => &request.source,
            Self::Permissions { program, .. } => &program.sdk,
        }
    }

    fn module(&self) -> Option<&String> {
        match self {
            Self::TypeScript(_) | Self::UngatedSdk(_) => None,
            Self::Permissions { program, .. } => program.module.as_ref(),
        }
    }
}

/// Tools whose operations have an equivalent in the public Macro SDK.
/// Keep unsupported capabilities discoverable rather than assuming every native
/// tool can be called through a dynamic proxy (there is no such proxy anymore).
pub fn covered_by_code_sdk(name: &str, user_tool: bool) -> bool {
    !user_tool
        && matches!(
            name,
            "ReadContent"
                | "ReadMetadata"
                | "EditDocument"
                | "ReadCanvas"
                | "EditCanvas"
                | "ApplyCanvasEdits"
                // macro.documents.spreadsheet(document).read(), calculate()
                // and applyEdits().
                | "ReadSpreadsheet"
                | "CalculateSpreadsheet"
                | "EditSpreadsheet"
                | "RenameDocument"
                | "MoveToProject"
                | "MoveToTrash"
                | "ReadDiscussion"
                | "Comment"
                // Document.commentOnText().
                | "CommentOnText"
                | "DeleteComment"
                | "EditComment"
                | "ResolveComment"
                | "ReadProject"
                | "CreateProject"
                | "SetFavorite"
                | "GetEntityProperties"
                | "SetEntityProperty"
                | "BulkSetEntityPropertyOptions"
                // task.logTime() and task.timeEntries().
                | "LogTime"
                | "ReadTimeEntries"
                // macro.properties.tags() and createTag(); PropertyOption edits.
                | "ListTags"
                | "CreateTag"
                | "EditTag"
                | "DeleteTag"
                | "ListInboxes"
                | "ListLabels"
                | "GetThread"
                | "ReadThread"
                | "UpdateThreadLabels"
                | "SetSenderPolicy"
                // macro.email.sendConfirmed runs the tool itself.
                | "SendConfirmedEmail"
                | "CreateChannel"
                // Channel.send() and Thread.reply(), with images and documents.
                | "SendChannelMessage"
                | "EditChannelMessage"
                | "DeleteChannelMessage"
                | "ReactToChannelMessage"
                | "ReadChannelMessages"
                | "ReadChannelThread"
                // Message.context().
                | "ReadChannelMessageContext"
                | "RenameChannel"
                // shareWithChannel() on every shareable item's handle.
                | "ShareWithChannel"
                | "ManageChannelParticipants"
                // macro.channels.dm() and macro.channels.private().
                | "OpenDirectMessage"
                | "ReadCallRecord"
                | "UpdateCallRecord"
                | "DeleteCallRecord"
                | "ListCalendars"
                | "ListCalendarEvents"
                // macro.calendar.createConfirmed runs the tool itself.
                | "CreateConfirmedCalendarEvent"
                | "UpdateCalendarEvent"
                | "DeleteCalendarEvent"
                // macro.calendar.teamAvailability().
                | "GetTeamAvailability"
                // macro.calendar.booking.
                | "ReadBookingSettings"
                | "UpdateBookingSettings"
                | "ListBookings"
                | "GetBookingInsights"
                | "GetBookingRescheduleSlots"
                | "ChangeBooking"
                | "ListBookingLinks"
                | "CreateBookingLink"
                | "EditBookingLink"
                | "ListNotifications"
                | "MarkNotificationsDone"
                | "MarkNotificationsSeen"
                // muteNotifications()/unmuteNotifications() on item handles.
                | "MuteNotifications"
                | "ListTeamMembers"
                | "CreateForm"
                | "EditForm"
                | "ReadForm"
                | "ListForms"
                | "SetFormAccess"
                | "CreateSkill"
                // macro.documents.skills() and SystemSkill.content().
                | "ListSkills"
                | "SearchSkills"
                | "ReadSkill"
                | "Decide"
                | "GenerateObject"
                // macro.documents.upload(), which sends the bytes through Macro.
                | "UploadFile"
                // macro.search, macro.workspace and macro.chats.
                | "ContentSearch"
                | "NameSearch"
                | "ListEntities"
                | "ReadChat"
                // macro.web.search() and macro.web.fetch().
                | "WebSearch"
                | "WebFetch"
                // macro.bots and Bot; a botCredential view is the card that
                // mints a token without the model ever reading it.
                | "IssueBotCredential"
                | "ListBots"
                | "CreateBot"
                | "ConfigureBot"
                | "DeleteBot"
                | "GetBotWebhooks"
                | "ManageBotChannelAccess"
                // macro.agents.coding(), macro.agents.list() and
                // macro.agentSessions.createManaged, which prompts an agent
                // its operator runs as well as a managed one.
                | "ListCodingAgents"
                | "DispatchCodingAgent"
                | "CreateAgentSession"
                // macro.connectedApps.discover and .addServer.
                | "DiscoverConnectors"
                | "ConnectMcpServer"
                // macro.agentSessions.byId(): log(), foldedLog(), rename(),
                // archive(), delete(), prompt(), control() and sharing.
                | "ReadAgentSession"
                | "ManageAgentSession"
                | "ReadAgentSessionSharing"
                | "UpdateAgentSessionSharing"
                // macro.databases: list(), schema(), query() and view ops.
                | "ListDatabases"
                | "DescribeDatabase"
                | "QueryDatabase"
                | "SaveDatabaseView"
                | "DeleteDatabaseView"
                // macro.routines.
                | "CreateRoutine"
                | "ListRoutines"
                | "ReadRoutine"
                | "UpdateRoutine"
                | "RunRoutine"
                | "DeleteRoutine"
                // macro.calendar.event(id).record() and addToCalendar().
                | "ReadCalendarEvent"
                | "AddSharedCalendarEvent"
                // macro.images.generate().
                | "GenerateImage"
                // document.copy(), database.duplicate() and project.rename().
                | "DuplicateItem"
                | "RenameItem"
                // macro.memory.read() and macro.memory.edit().
                | "ReadMemory"
                | "UpdateMemory"
                // User.activity(), macro.activity.mine() and Initiative.activity().
                | "GetUserActivity"
                | "ReadInitiativeActivity"
                // Document.readPresentation, editPresentation, copyPresentation
                // and renderPresentation, returned in a result's images.
                | "ReadPresentation"
                | "EditPresentation"
                | "RenderPresentation"
                // Document.readWord and editWord.
                | "ReadWordDocument"
                | "EditWordDocument"
                // Document.readDesign, readPhotoshop and readIllustrator.
                | "ReadDesign"
                | "ReadPhotoshopDocument"
                | "ReadIllustratorDocument"
                // macro.documents.create(), createSpreadsheet(), createCanvas()
                // and upload(); macro.tasks.create().
                | "CreateDocument"
                // Document.updateSharePermissions() and Project.updateSharePermissions().
                | "UpdateSharing"
                // macro.databases.saveQuery(), Database.saveQuery() and
                // DatabaseTable.saveQuery().
                | "SaveDatabaseQuery"
                // macro.crm: companyById(), createCompany(), createContact()
                // and importCompaniesCsv(); Company.addDomain() and
                // removeDomain().
                | "GetCompany"
                | "CreateCompany"
                | "CreateContact"
                | "ImportCompaniesCsv"
                | "AddCompanyDomain"
                | "RemoveCompanyDomain"
                // macro.crm.merges: previewCompanies() and mergeCompanies().
                | "PreviewMerge"
                | "MergeRecords"
                // macro.crm.pipelines and CrmPipeline.
                | "ListPipelines"
                | "CreatePipeline"
                | "FindPipelineEntries"
                | "AddToPipeline"
                | "UpdatePipelineEntries"
                | "RemoveFromPipeline"
                | "EditPipeline"
                | "ImportPipelineCsv"
                | "ExportPipelineCsv"
                // macro.initiatives and Initiative.update() and delete().
                // ReadInitiative: initiatives.byId() detail, description() and
                // properties through properties.bulkEntityProperties().
                | "ListInitiatives"
                | "ReadInitiative"
                | "CreateInitiative"
                | "UpdateInitiative"
                | "UpdateInitiativeSharing"
                | "DeleteInitiative"
                // Canvas.render(), returned in a result's images.
                | "RenderCanvas"
                // macro.imports: list(), track(), recordImported(),
                // importNotionPage() and ImportEntry.decline().
                | "ListImportEntities"
                | "CreateImportEntity"
                | "DeleteImportEntity"
                | "ImportNotionPage"
                // macro.agentSessions.updates(), whose cards an agentUpdates
                // view draws.
                | "ListAgentUpdates"
                // macro.agents.list() and Agent.update().
                | "ListAgents"
                | "ConfigureAgent"
        )
}

#[async_trait]
impl SessionCodeMode for CodeModeService {
    async fn execute(
        &self,
        session: &AgentSession,
        execution: ExecutionId,
        acting_as: ai_toolset::actor::ToolActor,
        turn: macro_uuid::Uuid,
        request: ProgramRequest,
        cancel: CancellationToken,
    ) -> Result<ExecutionReceipt, CodeModeError> {
        if self.0.executor.is_none() {
            return Err(CodeModeError::Unavailable);
        }
        if session.is_archived() {
            return Err(CodeModeError::Forbidden);
        }
        if self.0.turns.active(session.id).await? != Some(turn) || cancel.is_cancelled() {
            return Err(CodeModeError::Forbidden);
        }
        let owner = session
            .owner_user()
            .map_err(|_| CodeModeError::Forbidden)?
            .clone();
        // The turn just verified, not a second read of the active turn.
        let kind = if permissions_apply(session) {
            self.kind_for_turn(session.id, Some(turn), &owner).await
        } else {
            CodeModeKind::TypeScript
        };
        refuse_other_kind(kind, &request.program)?;
        let revision_of = match &request.program {
            Program::Source(_) | Program::Sdk(_) => None,
            Program::Revision(revision) => Some(revision.execution_id),
        };
        let planned = match request.program {
            // `refuse_other_kind` let it through only without a module.
            Program::Sdk(program) if kind == CodeModeKind::TypeScript => {
                let request = program.request(request.timeout_ms);
                validate_request(&request)?;
                Planned::UngatedSdk(request)
            }
            Program::Sdk(program) => {
                // Fail closed: with no gate wired, nothing unchecked runs.
                let gate = self
                    .0
                    .gate
                    .clone()
                    .ok_or_else(|| CodeModeError::Invalid(PERMISSIONS_UNAVAILABLE.into()))?;
                validate_sdk(&program, request.timeout_ms)?;
                Planned::Permissions {
                    program,
                    timeout_ms: request.timeout_ms,
                    gate,
                }
            }
            program => {
                let request = ExecuteRequest {
                    source: self.module(session.id, program).await?,
                    timeout_ms: request.timeout_ms,
                    module: None,
                    approved_methods: None,
                };
                validate_request(&request)?;
                Planned::TypeScript(request)
            }
        };
        let permit = Arc::clone(&self.0.admission)
            .try_acquire_owned()
            .map_err(|_| CodeModeError::Busy)?;
        let identity = ExecutionIdentity {
            execution,
            acting_as,
            session: session.id,
            conversation: session.conversation_id(),
            agent_id: session.bot_id,
            owner,
            turn,
        };
        let cancel = cancel.child_token();
        let _cancel_on_drop = cancel.clone().drop_guard();
        let service = self.clone();
        let span = tracing::info_span!(
            "code_mode.execution",
            agent_session_id = %session.id,
            execution_id = %execution,
            assigned_execution_id = tracing::field::Empty,
            revision_of = revision_of.map(tracing::field::display),
            source_bytes = planned.source().len(),
            status = tracing::field::Empty,
            activity = tracing::field::Empty,
            result_bytes = tracing::field::Empty,
        );
        // Finish the journal even when the MCP request future is dropped. The drop
        // guard cancels the runner; its final cleanup then persists the outcome.
        let session_id = session.id;
        // A turn whose content stays off traces keeps it off in the
        // execution, which runs on a task of its own.
        let withheld = genai_telemetry::content_withheld();
        tokio::spawn(genai_telemetry::withhold_content_if(
            withheld,
            async move {
                // Held for the run and the image reads after it; a permissions
                // program gives it back while it waits for its owner.
                let mut permit = Some(permit);
                let mut result = service
                    .run(identity, execution, planned, &mut permit, cancel)
                    .await;
                // Image reads stay inside the admission budget, and show only
                // files the account the execution acted as owns.
                if let Ok((receipt, acting_user)) = &mut result {
                    service
                        .attach_images(session_id, acting_user.as_ref(), receipt)
                        .await;
                }
                let result = result.map(|(receipt, _)| receipt);
                match &result {
                    Ok(receipt) => {
                        let span = tracing::Span::current();
                        span.record("status", tracing::field::debug(receipt.status));
                        span.record("activity", receipt.activity.len());
                        if let Some(value) = &receipt.result {
                            span.record("result_bytes", value.to_string().len());
                        }
                    }
                    Err(error) => {
                        tracing::error!(?error, "could not finish code execution journal");
                    }
                }
                drop(permit);
                result
            }
            .instrument(span.or_current()),
        ))
        .await
        .map_err(CodeModeError::Task)?
    }

    async fn read(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
        execution: ExecutionId,
    ) -> Result<ExecutionRecord, CodeModeError> {
        if access.entity().entity_type != EntityType::AgentSession {
            return Err(CodeModeError::Forbidden);
        }
        let session = access
            .entity()
            .entity_id
            .parse()
            .map(AgentSessionId::new_from_uuid)
            .map_err(|_| CodeModeError::Forbidden)?;
        let mut record = self.0.store.get(session, execution).await?;
        // A persisted nonterminal record cannot establish whether its process
        // survived. Expose the same uncertainty on journal reads and retries.
        record.error = execution_error(&record);
        Ok(record)
    }
}

/// Whether a program may return review references.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reviews {
    /// Session programs can persist review stacks and return their references.
    Allowed,
    /// Programs outside a session have nowhere to present a review.
    Rejected,
}

/// Interpret a finished program against the `{data, reviews?}` contract.
pub(super) fn settle(
    outcome: Outcome,
    reviews: Reviews,
) -> (ExecutionStatus, Option<serde_json::Value>, Option<String>) {
    match outcome {
        Outcome::Succeeded { mut value } => {
            if reviews == Reviews::Rejected {
                // Shared guides end with `reviews: []`; an empty list asks for nothing.
                if let Some(object) = value.as_object_mut()
                    && object.get("reviews") == Some(&serde_json::json!([]))
                {
                    object.remove("reviews");
                }
                let valid = value
                    .as_object()
                    .is_some_and(|object| object.len() == 1 && object.contains_key("data"));
                return if valid {
                    (ExecutionStatus::Succeeded, Some(value), None)
                } else {
                    (
                        ExecutionStatus::Failed,
                        Some(value),
                        Some(
                            "main must return exactly {data: JSON}; reviews are unavailable here."
                                .into(),
                        ),
                    )
                };
            }
            // Omitted reviews default to empty, but only on a result that is
            // otherwise valid; a rejected result is saved as returned.
            let valid = value.as_object().is_some_and(|object| {
                object.contains_key("data")
                    && object.get("reviews").is_none_or(|references| {
                        serde_json::from_value::<Vec<reviews::ReviewReference>>(references.clone())
                            .is_ok()
                    })
                    && object.get("images").is_none_or(|images| {
                        serde_json::from_value::<Vec<ReturnedImage>>(images.clone())
                            .is_ok_and(|images| images.len() <= MAX_RESULT_IMAGES)
                    })
                    && object
                        .keys()
                        .all(|key| matches!(key.as_str(), "data" | "reviews" | "images"))
            });
            if valid && let Some(object) = value.as_object_mut() {
                object
                    .entry("reviews")
                    .or_insert_with(|| serde_json::json!([]));
            }
            if valid {
                (ExecutionStatus::Succeeded, Some(value), None)
            } else {
                (
                    ExecutionStatus::Failed,
                    Some(value),
                    Some(format!(
                        "main must return {{data: JSON}}; optional reviews must be an array of {{kind, id}} references; optional images must be an array of at most {MAX_RESULT_IMAGES} SDK images, such as await canvas.render()."
                    )),
                )
            }
        }
        Outcome::Failed { error } => (ExecutionStatus::Failed, None, Some(error.message)),
        Outcome::Cancelled => (
            ExecutionStatus::Cancelled,
            None,
            Some("Execution cancelled. Unfinished calls may have taken effect.".into()),
        ),
        Outcome::TimedOut => (
            ExecutionStatus::TimedOut,
            None,
            Some("Execution timed out. Unfinished calls may have taken effect.".into()),
        ),
    }
}

/// What a session program's `main` receives: the session and this execution.
const SESSION_PROGRAM: ContextShape = ContextShape {
    session: true,
    execution: true,
    sdk_language: false,
};

/// What a permissions program's `main` receives: the same, typed as Macro's
/// SDK language.
const SDK_PROGRAM: ContextShape = ContextShape {
    session: true,
    execution: true,
    sdk_language: true,
};

/// Interpret a program that stopped at its check, before anything ran.
pub(super) fn settle_unrun(
    outcome: Outcome,
    reviews: Reviews,
) -> (ExecutionStatus, Option<serde_json::Value>, Option<String>) {
    match outcome {
        Outcome::Cancelled => (
            ExecutionStatus::Cancelled,
            None,
            Some("Execution cancelled before it started.".into()),
        ),
        Outcome::TimedOut => (
            ExecutionStatus::TimedOut,
            None,
            Some("Execution timed out while it was type-checked; nothing ran.".into()),
        ),
        outcome => settle(outcome, reviews),
    }
}

/// Reject a permissions program the runner would refuse, before anything
/// is recorded: the same limits as a TypeScript module, for each piece.
pub(super) fn validate_sdk(program: &SdkProgram, timeout_ms: u64) -> Result<(), CodeModeError> {
    let max = Limits::default().max_source_bytes;
    if program.sdk.trim().is_empty()
        || program.sdk.len() > max
        || program
            .module
            .as_ref()
            .is_some_and(|module| module.len() > max)
        || timeout_ms == 0
        || timeout_ms > 30_000
    {
        return Err(CodeModeError::Invalid("Provide a nonempty sdk program and an optional module, each at most 64 KiB, and timeout_ms between 1 and 30000.".into()));
    }
    Ok(())
}

/// Refuse a program of the other kind than the turn's, before anything is
/// recorded: a tool list the agent read before the kind changed can't run
/// the other mode, except a TypeScript turn's `sdk` program with no module
/// (the flag went off under a client that keeps its tool list).
fn refuse_other_kind(kind: CodeModeKind, program: &Program) -> Result<(), CodeModeError> {
    match (kind, program) {
        (CodeModeKind::TypeScript, Program::Source(_) | Program::Revision(_))
        | (CodeModeKind::Permissions, Program::Sdk(_)) => Ok(()),
        // A client whose tool list predates the flag going off: its program
        // runs ungated, as Macro's SDK language, like any of this turn's.
        (CodeModeKind::TypeScript, Program::Sdk(program)) if program.module.is_none() => Ok(()),
        (CodeModeKind::TypeScript, Program::Sdk(_)) => {
            Err(CodeModeError::Invalid(TYPESCRIPT_ONLY_PROGRAM.into()))
        }
        (CodeModeKind::Permissions, Program::Source(_) | Program::Revision(_)) => {
            Err(CodeModeError::Invalid(PERMISSIONS_ONLY_PROGRAM.into()))
        }
    }
}

#[async_trait]
impl CodeModeKinds for CodeModeService {
    async fn code_mode_kind(
        &self,
        session: AgentSessionId,
        owner: &MacroUserIdStr<'static>,
    ) -> CodeModeKind {
        // A turn that cannot be read in time resolves from the flag: it can
        // run nothing, as `execute` reads the same turn and refuses.
        let turn = match tokio::time::timeout(TURN_READ_BOUND, self.0.turns.active(session)).await {
            Ok(Ok(turn)) => turn,
            Ok(Err(error)) => {
                tracing::warn!(
                    ?error,
                    "could not read the active turn for its code-mode kind"
                );
                None
            }
            Err(_) => {
                tracing::warn!("active turn lookup for its code-mode kind timed out");
                None
            }
        };
        self.kind_for_turn(session, turn, owner).await
    }

    async fn claimed_turn_code_mode_kind(
        &self,
        session: AgentSessionId,
        turn: macro_uuid::Uuid,
        owner: &MacroUserIdStr<'static>,
    ) -> CodeModeKind {
        // Only looked up: a claimed turn is settled once `execute` verifies it.
        let settled = self.turn_kinds().get(session, turn);
        match settled {
            Some(kind) => kind,
            None => self.code_mode_kind(session, owner).await,
        }
    }
}

impl CodeModeService {
    /// `turn`'s kind (`None`: no turn is running): the one it was first
    /// given, whichever way the flag reads later, as its model was handed
    /// that kind's tool; else the owner's flag, kept for the turn.
    async fn kind_for_turn(
        &self,
        session: AgentSessionId,
        turn: Option<macro_uuid::Uuid>,
        owner: &MacroUserIdStr<'static>,
    ) -> CodeModeKind {
        if let Some(turn) = turn
            && let Some(kind) = self.turn_kinds().get(session, turn)
        {
            return kind;
        }
        // The flag first: a flag-off owner's turn never asks whether its
        // session is exempt.
        let kind = if self.0.rollout.enabled(owner).await
            && !self.0.typescript_sessions.keeps_typescript(session).await
        {
            CodeModeKind::Permissions
        } else {
            CodeModeKind::TypeScript
        };
        match turn {
            Some(turn) => self.turn_kinds().settle(session, turn, kind),
            None => kind,
        }
    }
}

/// Reject requests the runner would refuse, before minting a credential.
pub(super) fn validate_request(request: &ExecuteRequest) -> Result<(), CodeModeError> {
    if request.source.trim().is_empty()
        || request.source.len() > Limits::default().max_source_bytes
        || request.timeout_ms == 0
        || request.timeout_ms > 30_000
    {
        return Err(CodeModeError::Invalid("Provide a nonempty TypeScript module exporting main() of at most 64 KiB and timeout_ms between 1 and 30000.".into()));
    }
    Ok(())
}

fn receipt(record: &ExecutionRecord) -> ExecutionReceipt {
    ExecutionReceipt {
        execution_id: record.execution_id,
        status: record.status,
        activity: record.activity.clone(),
        result: record.result.clone(),
        error: execution_error(record),
        model_media: Vec::new(),
        permission: record.permission.clone(),
    }
}

/// The images a succeeded result returned; `settle` already checked them.
fn returned_images(receipt: &ExecutionReceipt) -> Vec<ReturnedImage> {
    if receipt.status != ExecutionStatus::Succeeded {
        return Vec::new();
    }
    receipt
        .result
        .as_ref()
        .and_then(|result| result.get("images"))
        .and_then(|images| serde_json::from_value(images.clone()).ok())
        .unwrap_or_default()
}

fn execution_error(record: &ExecutionRecord) -> Option<String> {
    if record.status == ExecutionStatus::Running {
        Some("Execution outcome is unconfirmed: it may still be running or may have been interrupted. This request did not replay the code. Check current state before retrying writes.".into())
    } else {
        record.error.clone()
    }
}

async fn active_turn(inner: &Inner, identity: &ExecutionIdentity) -> bool {
    // Retry transient pool contention without admitting a tool until shared
    // state confirms the original turn. A confirmed Stop never needs a retry.
    for attempt in 0..3 {
        match tokio::time::timeout(
            std::time::Duration::from_secs(1),
            inner.turns.active(identity.session),
        )
        .await
        {
            Ok(Ok(turn)) => return turn == Some(identity.turn),
            Ok(Err(error)) => tracing::warn!(?error, attempt, "could not read active session turn"),
            Err(_) => tracing::warn!(attempt, "active session turn lookup timed out"),
        }
        if attempt < 2 {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }
    false
}

#[cfg(test)]
pub(crate) mod test;
