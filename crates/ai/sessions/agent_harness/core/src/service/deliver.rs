//! Delivering one queued action to the running agent: announce it in the
//! channel, compose it with channel context, and prompt the runtime.

use super::*;
use crate::model::SandboxEgress;
use crate::telemetry::{
    ActionKind, ErrorCategory, HarnessMetrics, HarnessVariant, RuntimeRpcOperation,
    RuntimeRpcOutcome, SessionBridgeKind, SessionEventKind, TransportKind, duration_ms_i64,
};

/// How long a session goes without user-visible activity before a runtime's
/// dial stops restoring it.
const IDLE_SESSION_AFTER: chrono::TimeDelta = chrono::TimeDelta::hours(1);

/// How long adopting a live session waits for the runtime's `session/load`
/// handshake and history replay to complete before failing the open.
const ADOPT_ATTACH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// When Macro or the runtime last saw activity in `session`. `modified_at`
/// moves when a turn starts, runs, is stopped or blocks, never when it ends,
/// so an unfinished turn is read from the turn projection instead.
/// `runtime_activity` is the runtime's own `updatedAt` for it, when its
/// listing carries one; a runtime clock ahead of ours counts as now, never as
/// the future.
fn last_activity(
    session: &AgentSession,
    runtime_activity: Option<chrono::DateTime<chrono::Utc>>,
    now: chrono::DateTime<chrono::Utc>,
) -> chrono::DateTime<chrono::Utc> {
    runtime_activity.map_or(session.modified_at, |runtime| {
        runtime.min(now).max(session.modified_at)
    })
}

/// What a runtime's dial does with a session it listed.
pub(super) enum DialReattach {
    /// Restore it now, however many others the dial restores: work is in
    /// flight or waiting on it.
    Required,
    /// Seen active at this time, within [`IDLE_SESSION_AFTER`]: restore it
    /// now if the dial's eager cap has room, most recent first.
    Recent(chrono::DateTime<chrono::Utc>),
    /// Leave it to bind on its next prompt or delivery.
    Lazy,
    /// Archived, or not an external session.
    Skip,
}

enum NotificationRecovery {
    Pending,
    Running,
    Completed,
}

impl<
    Sessions,
    Containers,
    Announcer,
    Runtimes,
    PromptContext,
    PromptComposer,
    Egress,
    Lifecycle,
    Notifier,
>
    AgentHarnessInner<
        Sessions,
        Containers,
        Announcer,
        Runtimes,
        PromptContext,
        PromptComposer,
        Egress,
        Lifecycle,
        Notifier,
    >
where
    Sessions: AgentSessionService,
    Containers: ContainerManager,
    Announcer: SessionAnnouncer,
    Runtimes: RuntimeConnections,
    PromptContext: MessagePromptContext,
    PromptComposer: AgentPromptComposer,
    Egress: SandboxEgressProvisioner,
    Lifecycle: AgentSessionLifecyclePublisher,
    Notifier: AgentSessionNotifier,
{
    /// O(1) in-memory transport lookup for a session (zero database queries).
    ///
    /// Falls back to [`TransportKind::Unknown`] when an external session is not
    /// currently attached to a local runtime connection.
    pub(super) fn live_session_transport(
        &self,
        kind: AgentKind,
        session_id: AgentSessionId,
    ) -> TransportKind {
        match kind {
            AgentKind::InMemory => TransportKind::InProcess,
            AgentKind::SandboxedCoder | AgentKind::Cursor | AgentKind::CodexCloud => {
                TransportKind::Container
            }
            AgentKind::External => self
                .sessions
                .attached_connection(session_id)
                .and_then(|connection| self.runtimes.transport_of_connection(connection))
                .unwrap_or(TransportKind::Unknown),
        }
    }

    /// Restore the runtime transport without starting a new invocation.
    ///
    /// Every resume (a prompt to a disconnected session, notification
    /// recovery, a runtime's dial) comes through here, so the sandboxed
    /// coder's staff gate is asked here, before its sandbox is brought back:
    /// the backstop behind the earlier refusals at dispatch and recovery.
    pub(super) async fn reconnect(&self, session_id: AgentSessionId) -> Result<AgentSession> {
        self.reconnect_with(session_id, false).await
    }

    /// Restore the runtime transport without starting a new invocation. When
    /// `prefer_load` is true, an external runtime that supports `session/load`
    /// is asked to load (replaying history) even if it also supports
    /// `session/resume`.
    #[tracing::instrument(
        name = "agent.session.reconnect",
        err,
        skip_all,
        fields(
            agent.session.id = %session_id,
            agent.session.prefer_load = prefer_load,
            agent.harness.variant = tracing::field::Empty,
            agent.session.bridge_kind = tracing::field::Empty,
            agent.runtime.transport = tracing::field::Empty,
            agent.runtime.rpc_outcome = tracing::field::Empty,
            agent.runtime.error_category = tracing::field::Empty,
            agent.runtime.duration_ms = tracing::field::Empty,
        )
    )]
    async fn reconnect_with(
        &self,
        session_id: AgentSessionId,
        prefer_load: bool,
    ) -> Result<AgentSession> {
        let span = tracing::Span::current();
        let started = tokio::time::Instant::now();
        let mut harness_variant = HarnessVariant::Unknown;
        let mut bridge_kind = SessionBridgeKind::Unknown;
        let mut transport = TransportKind::Unknown;

        let result = match self.sessions.get_session(session_id).await {
            Ok(session) => match AgentKind::for_session(session.bot_id, &session.harness) {
                Ok(kind) => {
                    harness_variant = HarnessVariant::from_agent_kind(kind, &session.harness);
                    bridge_kind =
                        SessionBridgeKind::for_session(kind, session.acp_session_id.as_ref());
                    let res = self.reconnect_loaded(session, kind, prefer_load).await;
                    transport = self.live_session_transport(kind, session_id);
                    res
                }
                Err(error) => Err(error.into()),
            },
            Err(error) => Err(error.into()),
        };

        let elapsed = started.elapsed();
        let (outcome, error_category) = match &result {
            Ok(_) => (RuntimeRpcOutcome::Ok, ErrorCategory::None),
            Err(error) => {
                let category = ErrorCategory::from_harness_error(error);
                (RuntimeRpcOutcome::from_error_category(category), category)
            }
        };
        span.record("agent.harness.variant", harness_variant.as_str());
        span.record("agent.session.bridge_kind", bridge_kind.as_str());
        span.record("agent.runtime.transport", transport.as_str());
        span.record("agent.runtime.rpc_outcome", outcome.as_str());
        span.record("agent.runtime.error_category", error_category.as_str());
        span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
        HarnessMetrics::global().record_session_event(
            SessionEventKind::Reconnected,
            harness_variant,
            transport,
            bridge_kind,
            outcome,
            error_category,
        );
        HarnessMetrics::global().record_runtime_rpc(
            RuntimeRpcOperation::SessionReconnect,
            transport,
            outcome,
            error_category,
            elapsed,
        );
        result
    }

    async fn reconnect_loaded(
        &self,
        session: AgentSession,
        kind: AgentKind,
        prefer_load: bool,
    ) -> Result<AgentSession> {
        let session_id = session.id;
        super::admission::hold_coder_to_staff(kind, session.bot_id, session.owner_id.as_user())?;
        let permission_policy = self
            .permission_policy_for_session(session_id, session.bot_id)
            .await?;
        if kind.is_managed() {
            let container = self.containers.resume(session_id).await?;
            let mcp_servers = self
                .resumed_mcp_servers(
                    session_id,
                    kind,
                    session.owner_user()?,
                    &session.mcp_servers,
                )
                .await?;
            self.sessions
                .attach_session(
                    session_id,
                    container
                        .mcp_servers(mcp_servers)
                        .permission_policy(permission_policy),
                )
                .await?;
            // The sandbox is back; take waiting prompts from the store
            // so a restart cannot drop what was queued while this
            // replica was gone.
            self.restore_queue(session_id).await?;
        } else {
            // Ask a live runtime for its running agent's credential before
            // `bind` claims the session slot (and possibly the connection's
            // handshake, which would otherwise wait on `attach_session` below).
            // When no runtime is connected this returns `None` without waking
            // a computer or touching the stored hash; `bind` still decides
            // whether the session can attach.
            let presented = match &session.acp_session_id {
                Some(acp) => {
                    self.runtimes
                        .session_credential(session.bot_id, acp)
                        .instrument(tracing::info_span!(
                            "agent.session.credential_ask",
                            agent.session.id = %session.id,
                            agent.runtime.transport = tracing::field::Empty,
                            agent.runtime.rpc_outcome = tracing::field::Empty,
                            agent.runtime.error_category = tracing::field::Empty,
                            agent.runtime.duration_ms = tracing::field::Empty,
                        ))
                        .await
                }
                None => None,
            };
            // An external runtime is not ours to start - only its
            // operator can dial - but a bot whose runtime is already
            // connected just has not had this session bound to it
            // yet. That is the ordinary case: sessions bind when they
            // are prompted, not when the runtime dials, so the first
            // prompt after a reconnect is what restores the session.
            let Some(mut attachment) = self.runtimes.bind(session.bot_id, session_id).await else {
                // Kept in the session vocabulary so transports report
                // it as a disconnect, not an internal error.
                return Err(HarnessError::Session(AgentSessionError::Disconnected(
                    session_id,
                )));
            };
            if session.harness == harness_id::MACROD_HARNESS_SLUG {
                attachment = attachment.initial_model(session.model.clone());
            }
            if prefer_load {
                attachment = attachment.prefer_load();
            }
            let egress = self.external_egress(&session, presented).await?;
            self.sessions
                .attach_session(
                    session_id,
                    attachment
                        .permission_policy(permission_policy)
                        .mcp_servers(self.egress.external_mcp_servers(&egress)),
                )
                .await?;
            self.restore_queue(session_id).await?;
        }
        Ok(session)
    }

    /// Attach a freshly adopted external session to its live runtime via
    /// `session/load` and wait (bounded by [`ADOPT_ATTACH_TIMEOUT`]) for the
    /// load and history replay to finish.
    ///
    /// This does not deadlock with `macrod`: `macrod` issues
    /// `POST /agent-sessions` from an HTTP task independent of the WebSocket
    /// task that answers `session/load`, and here `AttachAdopted` routes to the
    /// replica holding `RuntimeRegistry`'s WebSocket connection while the
    /// session actor runs on its own spawned task.
    #[tracing::instrument(
        name = "agent.session.attach_adopted",
        err,
        skip(self),
        fields(
            agent.session.id = %session_id,
            agent.harness.variant = tracing::field::Empty,
            agent.session.bridge_kind = SessionBridgeKind::Adopted.as_str(),
            agent.runtime.transport = tracing::field::Empty,
            agent.runtime.rpc_outcome = tracing::field::Empty,
            agent.runtime.error_category = tracing::field::Empty,
            agent.runtime.duration_ms = tracing::field::Empty,
        )
    )]
    pub(super) async fn attach_adopted(&self, session_id: AgentSessionId) -> Result<()> {
        let span = tracing::Span::current();
        let started = tokio::time::Instant::now();
        let session = match self.reconnect_with(session_id, true).await {
            Ok(session) => session,
            Err(error) => {
                let elapsed = started.elapsed();
                let category = ErrorCategory::from_harness_error(&error);
                let outcome = RuntimeRpcOutcome::from_error_category(category);
                span.record("agent.runtime.transport", TransportKind::Unknown.as_str());
                span.record("agent.runtime.rpc_outcome", outcome.as_str());
                span.record("agent.runtime.error_category", category.as_str());
                span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
                let _ = self.sessions.close_session(session_id).await;
                return Err(error);
            }
        };
        let kind =
            AgentKind::for_session(session.bot_id, &session.harness).unwrap_or(AgentKind::External);
        let harness_variant = HarnessVariant::from_agent_kind(kind, &session.harness);
        let transport = self.live_session_transport(kind, session_id);
        span.record("agent.harness.variant", harness_variant.as_str());
        span.record("agent.runtime.transport", transport.as_str());

        let (result, outcome, category) =
            match tokio::time::timeout(ADOPT_ATTACH_TIMEOUT, self.sessions.wait_opened(session_id))
                .await
            {
                Ok(Ok(true)) => (Ok(()), RuntimeRpcOutcome::Ok, ErrorCategory::None),
                Ok(Ok(false)) | Ok(Err(_)) => {
                    let _ = self.sessions.close_session(session_id).await;
                    (
                        Err(HarnessError::Handshake(
                            "the runtime did not load the adopted session".to_owned(),
                        )),
                        RuntimeRpcOutcome::Error,
                        ErrorCategory::Handshake,
                    )
                }
                Err(_) => {
                    let _ = self.sessions.close_session(session_id).await;
                    (
                        Err(HarnessError::Handshake(
                            "timed out waiting for the runtime to load the adopted session"
                                .to_owned(),
                        )),
                        RuntimeRpcOutcome::Timeout,
                        ErrorCategory::Timeout,
                    )
                }
            };
        let elapsed = started.elapsed();
        span.record("agent.runtime.rpc_outcome", outcome.as_str());
        span.record("agent.runtime.error_category", category.as_str());
        span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
        result
    }

    /// The egress environment an external session binds with.
    ///
    /// The runtime's agent may still be running from an earlier bind, holding
    /// the token it was launched with; it cannot be handed a new one without
    /// a relaunch. So the caller asks a live runtime for that token before
    /// binding, and when it is the session's current one (its hash is the
    /// stored hash) it is restored, as a container's is: nothing is minted or
    /// stored, and the servers are listed fresh. Otherwise a new token is
    /// minted and stored, and any stale-credential mark left from an earlier
    /// agent is cleared: the runtime reports again after this load. The token
    /// is never recorded, only whether one was presented and matched.
    #[tracing::instrument(
        err,
        skip_all,
        fields(
            agent.session.id = %session.id,
            agent.session.credential_presented = tracing::field::Empty,
            agent.session.credential_matched = tracing::field::Empty,
            agent.session.credential = tracing::field::Empty,
        )
    )]
    async fn external_egress(
        &self,
        session: &AgentSession,
        presented: Option<agent_runtime_protocol_core::credential::PresentedCredential>,
    ) -> Result<SandboxEgress> {
        let span = tracing::Span::current();
        let owner = session.owner_user()?;
        span.record("agent.session.credential_presented", presented.is_some());
        if let Some(presented) = presented {
            let token = agent_egress_core::model::SessionToken::new(presented.expose());
            let matched = self
                .sessions
                .egress_token_hash(session.id)
                .await?
                .is_some_and(|stored| token.matches_hash(&stored));
            span.record("agent.session.credential_matched", matched);
            if matched {
                span.record("agent.session.credential", "restored");
                return self
                    .egress
                    .restore(
                        session.id,
                        owner,
                        token.as_str().to_owned(),
                        &session.mcp_servers,
                    )
                    .await;
            }
            tracing::warn!(
                "the runtime's agent holds a credential that is no longer the session's"
            );
        }
        let egress = self
            .egress
            .provision(session.id, owner, &session.mcp_servers)
            .await?;
        self.sessions
            .set_egress_token_hash(session.id, &egress.session_token_hash)
            .await?;
        if session.runtime_credential_stale {
            self.sessions
                .set_runtime_credential_stale(session.id, false)
                .await?;
        }
        span.record("agent.session.credential", "provisioned");
        Ok(egress.sandbox)
    }

    /// Load a live external session onto its runtime's new connection.
    ///
    /// Safe to repeat: a session already attached here on the runtime's
    /// current connection keeps its actor, one still on a displaced
    /// connection is stopped and attached afresh, and
    /// an archived or managed one is never started by a runtime's dial.
    /// Answers whether the session is attached here with its durable queue
    /// loaded, so the caller can dispatch what it holds. That holds for a
    /// session an earlier attempt attached before failing to load its queue,
    /// so a retry finishes the job instead of stranding the queue.
    #[tracing::instrument(
        err,
        skip(self),
        fields(
            agent.session.id = %session_id,
            agent.harness.variant = tracing::field::Empty,
            agent.session.bridge_kind = tracing::field::Empty,
            agent.runtime.transport = tracing::field::Empty,
            agent.session.reattached = tracing::field::Empty,
            agent.session.displaced_connection = tracing::field::Empty,
        )
    )]
    pub(super) async fn reattach(&self, session_id: AgentSessionId) -> Result<bool> {
        let span = tracing::Span::current();
        let session = self.sessions.get_session(session_id).await?;
        let kind = AgentKind::for_session(session.bot_id, &session.harness)?;
        let harness_variant = HarnessVariant::from_agent_kind(kind, &session.harness);
        let bridge_kind = SessionBridgeKind::for_session(kind, session.acp_session_id.as_ref());
        span.record("agent.harness.variant", harness_variant.as_str());
        span.record("agent.session.bridge_kind", bridge_kind.as_str());
        if session.is_archived() || kind != AgentKind::External {
            span.record(
                "agent.runtime.transport",
                self.live_session_transport(kind, session_id).as_str(),
            );
            span.record("agent.session.reattached", false);
            return Ok(false);
        }
        if self.sessions.attached_mcp_servers(session_id).is_some() {
            if self.on_current_connection(&session).await? {
                span.record(
                    "agent.runtime.transport",
                    self.live_session_transport(kind, session_id).as_str(),
                );
                span.record("agent.session.reattached", false);
                self.ensure_hydrated(session_id).await?;
                return Ok(true);
            }
            // Still bound to the socket this dial displaced: its actor is
            // winding down but has not left yet. Wait for it to go, or the
            // session would count as restored while the new connection drops
            // its frames.
            span.record("agent.session.displaced_connection", true);
            self.sessions
                .close_session(session_id)
                .instrument(tracing::info_span!("agent.session.close_displaced"))
                .await?;
        }
        match self.reconnect(session_id).await {
            Ok(_) => {
                let transport = self.live_session_transport(kind, session_id);
                span.record("agent.runtime.transport", transport.as_str());
                span.record("agent.session.reattached", true);
                HarnessMetrics::global().record_session_event(
                    SessionEventKind::Reattached,
                    harness_variant,
                    transport,
                    bridge_kind,
                    RuntimeRpcOutcome::Ok,
                    ErrorCategory::None,
                );
                Ok(true)
            }
            Err(error) => {
                let transport = self.live_session_transport(kind, session_id);
                let category = ErrorCategory::from_harness_error(&error);
                let outcome = RuntimeRpcOutcome::from_error_category(category);
                span.record("agent.runtime.transport", transport.as_str());
                HarnessMetrics::global().record_session_event(
                    SessionEventKind::Reattached,
                    harness_variant,
                    transport,
                    bridge_kind,
                    outcome,
                    category,
                );
                Err(error)
            }
        }
    }

    /// Whether `session`'s live actor here rides on the connection its
    /// runtime is connected on now, rather than one a redial displaced.
    async fn on_current_connection(&self, session: &AgentSession) -> Result<bool> {
        let Some(attached) = self.sessions.attached_connection(session.id) else {
            return Ok(false);
        };
        let current = self
            .runtimes
            .bound_harness(session.bot_id)
            .await
            .map_err(AgentSessionError::Unknown)?
            .and_then(|harness| self.runtimes.connection_of(harness));
        Ok(current == Some(attached))
    }

    /// What a runtime's dial does with one of the sessions it listed.
    ///
    /// Work that would otherwise wait or go unseen is always restored at
    /// dial time: a command in flight here, a turn the durable projection
    /// shows unfinished (still open, or open when the session disconnected,
    /// on any replica), or a durable queue nobody else dispatches. A session
    /// that Macro or the runtime (its listed `updatedAt`) saw active in the
    /// last hour is restored if the dial's eager cap has room.
    /// Everything else binds on its next prompt or delivery, which reconnects
    /// a detached session anyway; durable notifications and conversation
    /// recovery reach theirs through their own sweeps. Whether the session
    /// is already attached is left to `reattach`, on the session's worker.
    pub(super) async fn dial_reattach(
        &self,
        session_id: AgentSessionId,
        runtime_activity: &std::collections::HashMap<
            agent_client_protocol::schema::v1::SessionId,
            chrono::DateTime<chrono::Utc>,
        >,
    ) -> Result<DialReattach> {
        let session = self.sessions.get_session(session_id).await?;
        if session.is_archived()
            || AgentKind::for_session(session.bot_id, &session.harness)? != AgentKind::External
        {
            return Ok(DialReattach::Skip);
        }
        let listed_activity = session
            .acp_session_id
            .as_ref()
            .and_then(|acp| runtime_activity.get(acp))
            .copied();
        if self.busy.is_pending(session_id)
            || self.sessions.has_unfinished_turn(session_id).await?
            || !self
                .sessions
                .list_queued_actions(session_id)
                .await?
                .is_empty()
        {
            return Ok(DialReattach::Required);
        }
        let now = chrono::Utc::now();
        let last_activity = last_activity(&session, listed_activity, now);
        if now - last_activity < IDLE_SESSION_AFTER {
            return Ok(DialReattach::Recent(last_activity));
        }
        Ok(DialReattach::Lazy)
    }

    /// Reconcile a prior invocation before deciding whether a batch may run.
    async fn recover_batch(
        &self,
        session_id: AgentSessionId,
        batch: &agent_session_core::notifications::NotificationBatch,
    ) -> Result<NotificationRecovery> {
        use agent_session_core::{
            action_history::RecordedAction, notifications::NotificationOutcome,
        };
        let Some(store) = &self.notification_store else {
            return Ok(NotificationRecovery::Pending);
        };
        match self
            .sessions
            .recorded_action(session_id, batch.action_id)
            .await?
        {
            Some(RecordedAction::Finished {
                notification_noop, ..
            }) => {
                store
                    .complete(
                        batch.lease_id,
                        if notification_noop {
                            NotificationOutcome::Noop
                        } else {
                            NotificationOutcome::Delivered
                        },
                    )
                    .await?;
                Ok(NotificationRecovery::Completed)
            }
            Some(RecordedAction::Running { turn, .. }) => {
                let session = self.sessions.get_session(session_id).await?;
                // Claims demote matching legacy background actions. Neither
                // their old wire actor nor a newer turn can supply authority.
                let actor = self
                    .sessions
                    .turn_prompter(session_id)
                    .await?
                    .filter(|prompter| prompter.action_id == batch.action_id)
                    .and_then(|prompter| prompter.acting_user().cloned());
                // Do not rewrite turn_prompter: a batch attached to a real
                // prompt retains that user's authority across recovery.
                self.notification_batches.insert(session_id, batch.clone());
                self.busy.mark_turn(
                    session_id,
                    InFlightTurn {
                        action_id: batch.action_id,
                        turn,
                        actor,
                        announce: None,
                        announcement_message_id: None,
                        dispatched_at: chrono::Utc::now(),
                        bot_id: Some(session.bot_id),
                        speaks_as_chip: false,
                        presented: Vec::new(),
                        held_tool_calls: Vec::new(),
                    },
                );
                if !matches!(
                    self.sessions.management(session_id).await?,
                    SessionManagement::Ours
                ) && let Err(error) = self.reconnect(session_id).await
                {
                    self.notification_batches.remove(&session_id);
                    self.busy.clear(session_id);
                    store.release(batch.lease_id).await?;
                    return Err(error);
                }
                // Periodic serialized reconciliation checks this installed
                // batch too, including responses committed during attachment.
                Ok(NotificationRecovery::Running)
            }
            Some(RecordedAction::Interrupted { .. }) | None => {
                if batch.notifications.is_empty() {
                    return Err(AgentSessionError::from(
                        rootcause::report!("notification payload requires a compatible consumer")
                            .into_dynamic(),
                    )
                    .into());
                }
                Ok(NotificationRecovery::Pending)
            }
        }
    }

    /// Stage a waking batch, recovering completed attempts without invoking
    /// the model again when a process died between its response and the ack.
    #[tracing::instrument(name = "agent.notification.deliver", skip_all, fields(%session_id), err)]
    pub(super) async fn stage_notifications(&self, session_id: AgentSessionId) -> Result<()> {
        let Some(store) = &self.notification_store else {
            return Ok(());
        };
        for _ in 0..100 {
            // Snapshot the live state before the database claim so a final
            // sibling committing concurrently cannot open an incomplete batch.
            let hold = self
                .sibling_wakes
                .as_ref()
                .and_then(|watch| watch.sibling_wake_hold(session_id));
            let Some(batch) = store.claim_for_wake(session_id, hold).await? else {
                return Ok(());
            };
            // A sandboxed coder session whose owner is outside staff can never
            // be resumed for them, so its events are settled here, once, not
            // released to be claimed and refused again on every recovery tick.
            // A failed read is left to recovery, which releases the batch.
            let refused = self
                .sessions
                .get_session(session_id)
                .await
                .is_ok_and(|session| matches!(super::admission::coder_refused(&session), Ok(true)));
            if refused {
                store
                    .complete(
                        batch.lease_id,
                        agent_session_core::notifications::NotificationOutcome::Noop,
                    )
                    .await?;
                continue;
            }
            match self.recover_batch(session_id, &batch).await? {
                NotificationRecovery::Completed => continue,
                NotificationRecovery::Running => return Ok(()),
                NotificationRecovery::Pending => {}
            }
            if !batch.wake {
                store.defer_until_prompt(batch.lease_id).await?;
                continue;
            }
            for context in &batch.producer_contexts {
                genai_telemetry::propagation::link(&tracing::Span::current(), Some(context));
            }
            let owner = match self
                .continuing_owner(session_id, batch.action_id, &batch.notifications)
                .await
            {
                Ok(owner) => owner,
                Err(error) => {
                    store.release(batch.lease_id).await?;
                    return Err(error);
                }
            };
            let entry = QueuedEntry {
                action_id: batch.action_id,
                action: AgentAction::notification(batch.notifications.clone()),
                prompter: if owner.is_some() {
                    agent_session_core::model::PrompterKind::Program
                } else {
                    agent_session_core::model::PrompterKind::User
                },
                actor: owner,
                announce: None,
                context: None,
                announced: None,
                created_at: chrono::Utc::now(),
                client: None,
            };
            self.notification_batches.insert(session_id, batch);
            self.queues.requeue_front(session_id, entry);
            break;
        }
        Ok(())
    }

    /// The owner a waking batch acts for, as a program does (their access,
    /// never their word): only a batch the owner's own clicks caused, each
    /// answering a card, draft or plan a turn acting for the owner raised
    /// with nothing but such turns since
    /// ([`wake_authority`](crate::owner_wakes::wake_authority)).
    /// Anything else acts for nobody, so its calls wait for the owner. A
    /// batch sent again after an interruption already opened its turn, so it
    /// keeps the authority that turn was given at dispatch.
    async fn continuing_owner(
        &self,
        session_id: AgentSessionId,
        action_id: AgentActionId,
        notifications: &[agent_runtime_protocol_core::notification::Notification],
    ) -> Result<Option<MacroUserIdStr<'static>>> {
        use crate::owner_wakes::{may_act_for_owner, reviews_described, wake_authority};
        use agent_session_core::model::PrompterKind;
        let nobody = |reason: &'static str| -> Result<Option<MacroUserIdStr<'static>>> {
            tracing::info!(%session_id, reason, "waking batch acts for nobody");
            Ok(None)
        };
        if !may_act_for_owner(notifications) {
            return nobody("not_owner_caused");
        }
        let session = self.sessions.get_session(session_id).await?;
        let Some(owner) = session.owner_id.as_user() else {
            return nobody("no_owner");
        };
        let Some(previous) = self.sessions.turn_prompter(session_id).await? else {
            return nobody("no_previous_turn");
        };
        if previous.action_id == action_id {
            if previous.kind == PrompterKind::Program && previous.acting_user() == Some(owner) {
                tracing::info!(%session_id, "resent wake keeps the owner's turn");
                return Ok(Some(owner.clone()));
            }
            return nobody("resent_without_owner");
        }
        // A system turn may itself be owner-caused, which the walk judges;
        // anyone else's turn breaks the chain here.
        if previous.kind != PrompterKind::System && previous.acting_user() != Some(owner) {
            return nobody("latest_turn_not_owner");
        }
        let turns = self
            .sessions
            .recorded_turns(session_id, previous.action_id)
            .await?;
        let reviews: std::collections::BTreeSet<_> = reviews_described(notifications)
            .chain(
                turns
                    .iter()
                    .filter(|turn| turn.system)
                    .flat_map(|turn| reviews_described(&turn.notifications)),
            )
            .collect();
        let mut origins = std::collections::HashMap::new();
        if let Some(port) = &self.review_origins {
            for review in reviews.iter().copied() {
                // A review that cannot be read grants nothing, and must not
                // hold back the session's wakes, so it counts as untraced.
                match port.review_origin(session_id, review).await {
                    Ok(Some(origin)) => {
                        origins.insert(review, origin);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::warn!(%session_id, %review, error = ?error, "could not read a review's origin");
                    }
                }
            }
        }
        let authority = wake_authority(
            &turns,
            previous.acting_user() == Some(owner),
            notifications,
            owner,
            &origins,
        );
        tracing::info!(
            %session_id,
            for_owner = authority.for_owner,
            reason = authority.reason,
            passed_over = authority.passed_over,
            turns = turns.len(),
            reviews = reviews.len(),
            traced_reviews = origins.len(),
            "waking batch authority"
        );
        Ok(authority.for_owner.then(|| owner.clone()))
    }

    /// Attach quiet events, or recover the prior turn before dispatching this
    /// prompt. False means the caller must leave its real prompt queued.
    #[tracing::instrument(name = "agent.notification.deliver", skip_all, fields(%session_id, %action_id), err)]
    pub(super) async fn attach_notifications(
        &self,
        session_id: AgentSessionId,
        action_id: AgentActionId,
        action: &mut AgentAction,
    ) -> Result<bool> {
        if self.notification_batches.contains_key(&session_id) {
            return Ok(true);
        }
        let AgentAction::Prompt(prompt) = action else {
            return Ok(true);
        };
        let Some(store) = &self.notification_store else {
            return Ok(true);
        };
        for _ in 0..100 {
            let Some(mut batch) = store.claim(session_id, true).await? else {
                return Ok(true);
            };
            match self.recover_batch(session_id, &batch).await? {
                NotificationRecovery::Completed => continue,
                NotificationRecovery::Running => return Ok(false),
                NotificationRecovery::Pending => {}
            }
            store.bind_action(batch.lease_id, action_id).await?;
            batch.action_id = action_id;
            for context in &batch.producer_contexts {
                genai_telemetry::propagation::link(&tracing::Span::current(), Some(context));
            }
            prompt.notifications = Some(
                agent_runtime_protocol_core::notification::NotificationInput {
                    notifications: batch.notifications.clone(),
                    system_turn: false,
                },
            );
            self.notification_batches.insert(session_id, batch);
            return Ok(true);
        }
        Ok(true)
    }

    /// Deliver one already-composed action to the session's runtime.
    ///
    /// Announcing and composition are not this function's business: both
    /// belong to dispatch (see [`Self::dispatch_next`]), which is the only
    /// path a turn-occupying prompt travels. Non-turn-occupying actions
    /// (set-model, stop) arrive here directly and need neither.
    #[tracing::instrument(
        err,
        skip(self, command),
        fields(
            agent.session.id = %session_id,
            agent.action.kind = tracing::field::Empty,
            agent.harness.variant = tracing::field::Empty,
            agent.session.bridge_kind = tracing::field::Empty,
            agent.runtime.transport = tracing::field::Empty,
            agent.runtime.rpc_outcome = tracing::field::Empty,
            agent.runtime.error_category = tracing::field::Empty,
            agent.runtime.duration_ms = tracing::field::Empty,
        )
    )]
    pub(super) async fn deliver(
        &self,
        session_id: AgentSessionId,
        command: DeliverAction,
    ) -> Result<()> {
        let span = tracing::Span::current();
        let action_kind = ActionKind::of(&command.action);
        span.record("agent.action.kind", action_kind.as_str());

        let started = tokio::time::Instant::now();
        let mut observed_session = None;
        let result = self
            .deliver_action(session_id, command, &mut observed_session)
            .await;
        let elapsed = started.elapsed();

        // Populate session telemetry solely from in-memory connection state and
        // any session row `deliver_action` already loaded (zero extra DB reads).
        let (harness_variant, bridge_kind, transport) = match observed_session.as_ref() {
            Some(session) => {
                let kind = AgentKind::for_session(session.bot_id, &session.harness)
                    .unwrap_or(AgentKind::External);
                let variant = HarnessVariant::from_agent_kind(kind, &session.harness);
                let bridge = SessionBridgeKind::for_session(kind, session.acp_session_id.as_ref());
                let transport = self.live_session_transport(kind, session_id);
                (variant, bridge, transport)
            }
            None => {
                let transport = self
                    .sessions
                    .attached_connection(session_id)
                    .and_then(|connection| self.runtimes.transport_of_connection(connection))
                    .unwrap_or(TransportKind::Unknown);
                (
                    HarnessVariant::Unknown,
                    SessionBridgeKind::Unknown,
                    transport,
                )
            }
        };
        let (outcome, error_category) = match &result {
            Ok(()) => (RuntimeRpcOutcome::Ok, ErrorCategory::None),
            Err(error) => {
                let category = ErrorCategory::from_harness_error(error);
                (RuntimeRpcOutcome::from_error_category(category), category)
            }
        };
        span.record("agent.harness.variant", harness_variant.as_str());
        span.record("agent.session.bridge_kind", bridge_kind.as_str());
        span.record("agent.runtime.transport", transport.as_str());
        span.record("agent.runtime.rpc_outcome", outcome.as_str());
        span.record("agent.runtime.error_category", error_category.as_str());
        span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
        HarnessMetrics::global().record_session_event(
            SessionEventKind::ActionDelivered,
            harness_variant,
            transport,
            bridge_kind,
            outcome,
            error_category,
        );
        HarnessMetrics::global().record_runtime_rpc(
            RuntimeRpcOperation::ActionDeliver,
            transport,
            outcome,
            error_category,
            elapsed,
        );
        result
    }

    async fn deliver_action(
        &self,
        session_id: AgentSessionId,
        command: DeliverAction,
        observed_session: &mut Option<AgentSession>,
    ) -> Result<()> {
        let DeliverAction {
            id,
            action,
            actor,
            announce: _,
            context: _,
            client: _,
            prompter: _,
        } = command;

        if !matches!(action, AgentAction::Stop)
            && let Some(policy) = &self.conversations
        {
            let session = observed_session.insert(self.sessions.get_session(session_id).await?);
            policy
                .authorize_prompt(session_id, session.bot_id, if matches!(&action, AgentAction::Prompt(prompt) if prompt.notifications.as_ref().is_some_and(|input| input.system_turn)) { session.owner_id.as_user() } else { actor.as_ref() })
                .await?;
        }
        if action.occupies_turn() {
            self.admit_session_id(session_id).await?;
            self.refresh_mcp_servers(session_id).await;
            self.refresh_permission_policy(session_id).await;
        }

        match self
            .sessions
            .send_action(session_id, actor.clone(), action.clone(), id)
            .await
        {
            Ok(()) => {}
            // Nothing is attached, so get this session onto a transport and
            // retry against it. Same id: the first attempt never reached the
            // wire.
            Err(error @ AgentSessionError::Disconnected(_))
                if matches!(action, AgentAction::RespondToPermission(_)) =>
            {
                return Err(error.into());
            }
            Err(AgentSessionError::Disconnected(_)) => {
                let session = self.reconnect(session_id).await?;
                if action.occupies_turn() {
                    self.admit_session(&session).await?;
                }
                *observed_session = Some(session);
                self.sessions
                    .send_action(session_id, actor, action, id)
                    .await?;
            }
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }

    /// Compose a prompt in place. Compact and other actions are left as-is.
    ///
    /// A prompt that names an origin is only composed while the actor may
    /// still write there. Why the agent was called arrives with the prompt,
    /// read by whatever triggered it; nothing here reads the conversation. The
    /// prompt that opens a session's first turn also carries the session's
    /// instructions, unless its runtime already reads them as a system prompt.
    pub(super) async fn compose_action(
        &self,
        session_id: AgentSessionId,
        action: &mut AgentAction,
        actor: Option<&MacroUserIdStr<'static>>,
        announce: Option<&AnnounceOrigin>,
        context: Option<&TriggerContext>,
        first_turn: bool,
    ) -> Result<()> {
        let AgentAction::Prompt(prompt) = action else {
            return Ok(());
        };
        let session = self.sessions.get_session(session_id).await?;
        // Every prompt names the agent itself, so it can tell a message that
        // calls it by name from one meant for someone else.
        let agent = self.sessions.session_bot(session.bot_id).await?;
        // Every prompt names the owner and its sender, so the agent can tell
        // a request from the person whose access it spends from anyone
        // else's. A session owned by a bot or team has no person to name.
        let people = session.owner_id.as_user().map(|owner| PromptPeople {
            owner: owner.clone(),
            sender: actor.cloned(),
        });
        let raw_prompt = prompt.prompt.clone();
        let folds_instructions =
            AgentKind::for_session(session.bot_id, &session.harness)?.folds_instructions();
        let instructions = Some(&session)
            .filter(|_| first_turn && folds_instructions)
            .and_then(|session| session.instructions.as_deref())
            .filter(|instructions| !instructions.trim().is_empty());
        let instructions = instructions.into_iter().collect::<Vec<_>>().join("\n\n");
        if let Some(origin) = announce {
            self.authorize_prompt_origin(origin, actor).await?;
        }
        prompt.prompt = self
            .prompt_composer
            .compose(
                &raw_prompt,
                (!instructions.is_empty()).then_some(instructions.as_str()),
                Some(&agent),
                people.as_ref(),
                context,
            )
            .await?;
        prompt.set_name_source(raw_prompt);
        Ok(())
    }

    /// Recheck the actor's access to the origin. Authorization is not
    /// optional: a prompt that names an origin was posted by a user, and one
    /// who may no longer write there sends nothing.
    pub(super) async fn authorize_prompt_origin(
        &self,
        origin: &AnnounceOrigin,
        actor: Option<&MacroUserIdStr<'static>>,
    ) -> Result<()> {
        let actor = actor.ok_or_else(|| {
            HarnessError::PromptContext(rootcause::report!(
                "message prompts require an acting user"
            ))
        })?;
        self.prompt_context.authorize_origin(actor, origin).await
    }

    /// Who, if anyone, should be told that this landed.
    ///
    /// Only prompts are announced, and only when the caller named an origin
    /// to answer back into. A session has no channel of its own, so an origin
    /// is never redundant.
    pub(super) async fn announcement(
        &self,
        session_id: AgentSessionId,
        action: &AgentAction,
        actor: Option<&MacroUserIdStr<'static>>,
        announce: Option<AnnounceOrigin>,
        prompted_message_id: MessageId,
    ) -> Result<Option<SessionAnnouncement>> {
        let (Some(origin), Some(triggered_by), AgentAction::Prompt(prompt)) =
            (announce, actor, action)
        else {
            return Ok(None);
        };

        // The announcement posts as the session's own bot, which only the
        // row remembers.
        let session = self.sessions.get_session(session_id).await?;
        let is_coding = if origin.reply_placement == crate::model::ReplyPlacement::Thread {
            self.reply_persona(&session).await?.is_coding
        } else {
            false
        };

        Ok(Some(SessionAnnouncement {
            reply_message_id: None,
            reply_placement: origin.reply_placement,
            reuse_origin_message: origin.reuse_origin_message,
            session_id,
            bot_id: session.bot_id,
            is_coding,
            origin_parent: origin.parent,
            origin_thread_id: origin.thread_id,
            origin_message_id: origin.message_id,
            prompted_message_id,
            prompted_content: prompt.prompt.clone(),
            triggered_by: triggered_by.clone(),
        }))
    }

    /// Tell the thread what an announced turn's reply should say now: how
    /// the turn ended, or that it is waiting on the user.
    ///
    /// Best-effort, like every lifecycle publish: the turn is over or still
    /// running regardless, and the queue behind it drains whether or not the
    /// thread hears. The bot and its persona are re-read as they were when
    /// the turn was announced. A turn nobody announced - no origin, no
    /// actor, or no message posted - has nothing to resolve. Whether the
    /// persona's message needs resolving at all is the announcer's call.
    pub(super) async fn resolve_reply(
        &self,
        session_id: AgentSessionId,
        turn: Option<&InFlightTurn>,
        mut outcome: ReplyOutcome,
    ) {
        let Some(turn) = turn else {
            return;
        };
        let terminal = !matches!(
            outcome,
            ReplyOutcome::NeedsInput { .. }
                | ReplyOutcome::AwaitingApproval(_)
                | ReplyOutcome::Resumed
        );
        if terminal && turn.announce.is_none() {
            self.complete_external_reply(session_id, turn.action_id, turn.turn, outcome.clone())
                .await;
        }
        let in_segments = turn.announce.as_ref().is_some_and(|origin| {
            origin.reply_placement.voice_style() == crate::model::VoiceStyle::Segments
        });
        // A reply shown in segments is shown once its turn has ended. While
        // the turn waits on a question or an approval, it is answered live
        // and the bot's typing says it is waiting.
        if in_segments && !terminal {
            return;
        }
        let conversation_store = self.conversation_turns.as_ref().filter(|_| {
            turn.announce.as_ref().is_some_and(|origin| {
                origin.reply_placement == crate::model::ReplyPlacement::Timeline
            })
        });
        let _reply_lease = if terminal && let Some(store) = conversation_store {
            match store.claim_reply(turn.action_id).await {
                Ok(Some(lease)) => Some(lease),
                Ok(None) => return,
                Err(error) => {
                    tracing::error!(?error, %session_id, "could not claim conversation reply reconciliation");
                    return;
                }
            }
        } else {
            None
        };
        let mut turn = turn.clone();
        let mut saved_reply = Vec::new();
        if terminal && let Some(store) = conversation_store {
            match store.by_action(turn.action_id).await {
                Ok(Some(record)) if record.reply_finalized => return,
                Ok(Some(record)) => {
                    // Another replica may have reserved more reply IDs since
                    // the caller read this turn. Always use the durable flight
                    // read under the reply lease, including after a failed post.
                    let Some(saved_flight) = record.in_flight else {
                        return;
                    };
                    turn = saved_flight;
                    if let Some(saved) = record.outcome {
                        outcome = saved;
                    }
                    saved_reply = record.reply_segments.unwrap_or_default();
                }
                Err(error) => {
                    tracing::error!(?error, %session_id, "could not read the durable conversation reply state");
                    return;
                }
                Ok(None) => return,
            }
        }
        let resolved = if in_segments {
            self.present_final(session_id, &turn, outcome.clone(), saved_reply)
                .await
        } else {
            let segments = if turn.speaks_as_chip {
                Vec::new()
            } else {
                crate::presenter::turn_segments(&self.reported_segments(session_id, turn.turn))
            };
            self.resolve_announced_reply(
                session_id,
                turn.announcement_message_id,
                turn.announce.as_ref(),
                turn.actor.as_ref(),
                outcome.clone(),
                turn.turn,
                segments,
            )
            .await
        };
        if resolved
            && terminal
            && let Some(store) = conversation_store
            && let Err(error) = store.finalize_reply(turn.action_id, &outcome).await
        {
            tracing::error!(?error, %session_id, "failed to mark the conversation reply finalized");
        }
    }

    /// Resolve an announcement even when its queued command never opened a turn.
    #[expect(
        clippy::too_many_arguments,
        reason = "each argument is a separate fact about the reply; bundling them only moves the list"
    )]
    pub(super) async fn resolve_announced_reply(
        &self,
        session_id: AgentSessionId,
        message_id: Option<macro_uuid::Uuid>,
        origin: Option<&AnnounceOrigin>,
        actor: Option<&MacroUserIdStr<'static>>,
        outcome: ReplyOutcome,
        turn: agent_fold_core::model::TurnId,
        segments: Vec<agent_fold_core::model::ProjectedSegment>,
    ) -> bool {
        let (Some(message_id), Some(origin), Some(triggered_by)) = (message_id, origin, actor)
        else {
            return true;
        };
        // An assignment announces a session link, not a discussion reply.
        // Later user messages have their own origins and can still be answered.
        if origin.reuse_origin_message {
            return true;
        }
        let session = match self.sessions.get_session(session_id).await {
            Ok(session) => session,
            Err(error) => {
                tracing::error!(
                    error = ?error,
                    %session_id,
                    %message_id,
                    "leaving a turn's reply unresolved: session row unavailable"
                );
                return false;
            }
        };
        // A timeline reply remains resolvable if its persona was deleted
        // during the turn. The session preserves its author identity.
        let is_coding = if origin.reply_placement == crate::model::ReplyPlacement::Timeline {
            false
        } else {
            match self.reply_persona(&session).await {
                Ok(persona) => persona.is_coding,
                Err(error) => {
                    tracing::error!(
                        error = ?error,
                        %session_id,
                        %message_id,
                        "leaving a turn's reply unresolved: the session's persona is unavailable"
                    );
                    return false;
                }
            }
        };
        if let Err(error) = self
            .announcer
            .resolve(ResolvedReply {
                session_id,
                bot_id: session.bot_id,
                is_coding,
                message_id,
                origin_parent: origin.parent.clone(),
                triggered_by: triggered_by.clone(),
                outcome: outcome.clone(),
                turn,
                segments,
            })
            .await
        {
            tracing::error!(
                error = ?error,
                %session_id,
                %message_id,
                "failed to resolve a turn's reply in its thread"
            );
            false
        } else {
            true
        }
    }
}
