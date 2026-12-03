# agent_session

## What it is

Part of agent sessions: the coding-agent session entity itself — lifecycle,
control, sharing, and the Postgres/HTTP surface every agent-harness
consumer talks to.

## Start here

- `core/src/service.rs` + `core/src/ports.rs`: the session service and
  its ports — the widest surface in the crate.
- `core/src/lifecycle.rs`: create/resume/stop state machine.
- `core/src/model.rs`: the `AgentSession` entity shape.
- `core/src/turn_state.rs` + `core/src/control.rs`: per-turn state and
  the control-plane commands (used by held tool-call approvals).
- `inbound/src/axum_router.rs`: the HTTP surface. `GET /{id}/log` serves raw
  frames for the web client's wasm fold; `GET /{id}/log/folded` serves the
  same fold run server-side for the SDK and agents.
- `core/src/read.rs` and `inbound/src/toolset/read_agent_session.rs`: bounded,
  view-authorized conversation reads using the shared transcript fold.
- `core/src/coding_agents.rs` + `inbound/src/coding_agents.rs`: coding persona
  discovery and dispatch; `GET /coding-agents` serves the signed-in user's
  listing to the SDK, the `/internal/coding-agents` commands serve tools.
- `core/src/updates.rs`: owner-scoped blocked and stalled coding-session updates,
  capped to 25 sessions before folding their logs. Served to the caller by
  `GET /agent-sessions/updates` (`inbound/axum_router/updates.rs`) and to the
  `ListAgentUpdates` tool by `/internal/coding-agents/updates`. In code mode,
  `macro.agentSessions.updates()` reads the route and an `agentUpdates` view
  draws the cards, only for sessions the viewer owns.
- `core/src/session_task.rs`: a session's task. The `link_task` MCP tool and
  `PUT /agent-sessions/{id}/task` (`inbound/axum_router/task.rs`, owner only)
  share `SessionTasks::link_task`. Linking the session's pull request to its
  task (`TaskPullRequestLinker`, given the session owner) also stores the pull
  request's record, in `github`'s `PullRequestTaskLinkService`.
- `outbound/src/postgres.rs`: the session repository.
- `outbound/src/broker_lifecycle_publisher.rs` /
  `broker_log_realtime.rs`: Kafka publication of lifecycle and log events.

## Scope

- Owns: session identity, lifecycle, sharing/audience, credentials, pull
  request links, and the Postgres/HTTP/Kafka adapters for all of that.
- Not here: container provisioning and runtime wiring → `agent_harness`,
  `agent_inmem`; PR diff capture → `agent_changes`; the ACP wire format →
  `agent_runtime_protocol`.

## Boundaries

- `core/` owns the current domain models, ports and services, including the
  one `search::AgentSessionSearchMetadata` declaration and search allowlist
  service. `agent_session::domain` reexports `agent_session_core` directly.
- `inbound/` owns HTTP and tool adapters; `outbound/` owns the database,
  broker and client implementations. Existing feature names and facade
  defaults remain the caller API. Concrete adapter activation belongs to
  these adapters, while domain admission/schema gates stay in Core.

- Depends on: `agent_runtime_protocol`, `agent_fold`, `jev_classifier`, `teams`,
  `macro_authorization`.
- Used by: `agent_harness`, `agent_inmem`, `agent_egress`, `agent_trigger`,
  `agent_changes`, `agent_session_realtime`, `agent_tools` (coding-agent
  toolset), `complete_graph`, `graphql_registered_work`, `webhook`,
  `search_service`, `soup_realtime_outbound`,
  and the cloud-agent crates (`cursor_cloud_agents`, `codex_cloud_agents`).

## Recipes

- Add a session field: `core/src/model.rs` → `outbound/src/postgres.rs`
  (migration + query) → `inbound/src/axum_router.rs` (DTO) if exposed over
  HTTP.
- Add a lifecycle transition: `core/src/lifecycle.rs` → `core/src/service.rs`
  → `outbound/src/broker_lifecycle_publisher.rs` if it should publish.

## Tool contracts

- `inbound/src/toolset/`: session reads, creation, lifecycle actions, and sharing. Mutations preserve acting-user identity and existing owner/edit receipts; internal controls accept only prompt/stop, never human approvals. Only directly authenticated users with edit access may answer permissions or elicitations; agent programs and runtimes cannot answer. `link_task` returns a `mention` chip to paste when naming the task.

`release_session` stops an idle actor silently (`CloseReason::Released`): the
actor refuses with `SessionRelease::Busy` unless its machine is live with no
turn, permission request, elicitation or queued action; otherwise it flushes
buffered frames and stops without the `disconnected` frame, telemetry close or
`session_stopped` callback that every other stop has, and its claim is
released under its fence. Use it only to free memory; a stop anyone should
see goes through `close_session`.

Internal action recovery uses `AgentSessionService::recorded_action`, which reads
one durable log snapshot including pre-load frames. Keep this separate from the
effective history served to transcript readers: replayed prompts lose action IDs.
A prompt sent again after a disconnect reads as running; only a disconnect
after its latest send makes it interrupted.

`domain/notifications.rs` owns durable typed system-event production and the
transaction-aware producer port. `outbound/notifications.rs` owns the outbox
queries and leased batches. Retain unreadable payloads for a delayed retry; a
previously bound action stays whole and returns its identity for runtime
reconciliation, even when this consumer cannot decode its input.
Fresh unreadable rows keep no action identity and do not block valid siblings.
Await rollback on empty or blocked claims so their session lock is released
before the next real prompt attempts to attach quiet events.
Discovery uses bounded cursor pages so callers can
advance past unavailable sessions. Quiet batches bind to the actual prompt action ID;
notification-only turns record `PrompterKind::System` and no human authority,
except a batch of only `app.connected` events whose connect buttons the
owner's turns offered, with no one else's turn and no system turn since,
which the harness records as `Program` for the owner (see `agent_harness`'s
`continues_for_owner`).
A prompt from a program (`ControlPrincipal::Program`, including a session
created with a first prompt) or a routine's agent step, and a queued prompt a
program rewrote, record `PrompterKind::Program`: the user's access, never the
user's decision. The kind rides `ControlEvent` and three decoded paths: the
`turn_prompter_kind` column, `StoredQueuedAction.prompter`, and the harness
command's `prompter` (`DeliverAction`, `EditQueued`). All three decode through
`PrompterKind::from_stored`: an unknown kind reads as `System`, with no acting
user and so no owner access, and logs a warning; a missing one reads as
`user`. An edit keeps the less trusted of the prompt's and the editor's kinds.
Never expose notification metadata through public session controls. Notification
sessions read original log frames across load boundaries to retain trusted event
provenance when runtimes echo their prompt history. A log trigger records this
once as `agent_session.has_trusted_notifications`; history reads test that flag,
never the log's JSON. Queue reads discard legacy
private-context entries; the migration bridge preserves their review outcomes
without restoring owner authority. Claim legacy actions with a conditional
update of only their matching prompter; recover acting identity from that
persisted prompter, never from an old wire actor or a newer user turn.
`TurnPrompter.client` (`turn_prompter_client`) is the app tab a person typed
the turn's prompt in (`ControlRequest.clientId`, or `promptClientId` on a
create carrying the first prompt). `ControlPrincipal::admit_client` admits it
on both paths: refused from runtimes, dropped for programs. Every
`set_turn_prompter` overwrites it, a system turn never stores one, and it only
addresses that person's own tab (`agent_code_mode`'s `ui_commands`).

`agent_session.runtime_credential_stale` is what the runtime last said with
`_session/credential_stale` (the session actor's `Effect::RuntimeCredential`,
through `SessionTurnObserver::runtime_credential`): its running agent holds a
Macro credential the session has replaced. `set_runtime_credential_stale`
writes only a change and then publishes `publish_updated`; the session
response and `HarnessSession` expose it.

Archive state lives on `agent_session`: `archived_by`
(`agent_session_archive_cause`: `user`, `pull_request_merged`,
`runtime_closed`; NULL is active) and `archived_at`. A person archiving sets
`user`; restoring clears both. `is_archived` remains only while older replicas
roll out; a trigger mirrors it, and no code may read or write it.

Auto-archive (`domain/auto_archive.rs`, `outbound/postgres/auto_archive.rs`,
`inbound/axum_router/auto_archive.rs`): opt-in triggers (pull requests merged,
runtime deliberately closed). User defaults are columns on
`user_agent_coding_preferences`; per-session overrides are nullable
`agent_session.auto_archive_on_*` columns (NULL follows the owner).
`auto_archive` locks the row and archives only an idle session with no queued
prompts that does not answer a conversation, setting `archived_by` to the
trigger and `auto_archived_at`. `auto_archived_at` is never cleared, even on
restore, so a session auto-archives at most once. A session archives for pull
requests once every linked pull request is closed and at least one merged;
links with no `github_pull_request` row count as open.

Registered work (`domain/work_registration.rs`, `outbound/postgres/work_registration.rs`,
`inbound/axum_router/work_registration.rs`, `inbound/work_registration_sweep.rs`): any account
registers a session it can edit as its work; registering shares nothing, and readers see only
sessions they can view. Rows in `work_registration` end, never delete, and a later turn does
not bring one back. Finished pull requests end them from the pull request consumer regardless
of auto-archive preferences; every archive path ends them in its own transaction, so a new
archive path must call `end_work_registrations_on_archive`; the sweep ends idle and blocked
sessions and catches up on the rest, in one guarded statement that is safe across replicas.
GraphQL is `graphql_registered_work`.

Session lists: `SessionListRealtime` (`core/src/work_registration.rs`) wraps a session service's
realtime so every session's list-field changes (turn state, rename, archive, pull request,
branch, task: whatever calls `publish_updated`, `publish_turn_updated` or `publish_renamed`)
reach its viewers as Soup patches (`soup_realtime_outbound::agent_sessions::SoupWorkRegistrationSignal`),
for their Soup lists and registered work; wrap any new publisher of list-field changes. The
signal is best effort, spawned off the caller under an `agent_session.soup_patch` span. A
session entering lists (`opened`, including a warm claim) or leaving them (`deleted`) reaches
them from the lifecycle topic instead, through `soup_realtime`'s consumer.

Followers: a session started from a thread (`SessionPurpose::visibility`, any
agent) is `hidden`. The harness calls `add_follower` beside `set_turn_prompter`
for a prompt typed into the session itself (`QueuedEntry::direct_prompter`: a
human prompt with no `announce` origin and no trigger `context`), recording an
`agent_session_follower` row; Soup lists hidden sessions for their followers.
A session a task assignment opens (origin `task_assigned`, or
`project_inherited` when a task takes a Project's agents) is followed by its
owner in the transaction that creates it (`SessionPurpose::owner_follows`),
managed or opened by an external runtime: the owner is the person behind the
assignment, or the runtime's acting user. Thread mentions stay unfollowed, as
do runtime-forwarded triggers, system and bot turns. Following never grants
access.

Session names: the first prompt names a session (`set_name_if_default`), and
after each turn that ends with a reply, `domain/retitle.rs` hands the
conversation digest to the namer. `name_generation::ClassifiedRetitle` asks Jev
whether the name stopped fitting (threshold 0.8) before Haiku proposes a new
one. Only names with `agent_session.name_is_generated` are retitled; a rename
through `set_name` clears it, so a name a person chose is never replaced.

Activity: `domain/lifecycle_activity.rs` maps lifecycle events for DSS's activity
consumer. `opened` for a person-started session is their Created activity,
which places it in Home's own work as soon as its row commits; `deleted` purges
it. The harness publishes `opened` before provisioning the sandbox, so keep it
there.

Activity summaries: `domain/activity_summary.rs` is a turn observer the
harness binds next to the queue. For each running turn it keeps one task that
summarizes the newest activity rows of `TurnSignal::Progressed` (labels and
details already shown to readers, never tool input or output) with
`outbound/activity_summarizer.rs` (Nemotron), resting 4s for the first 10 lines
and 15s after, at most 120 per turn; calls made while it rests coalesce. Lines go
to viewers only, through `AgentSessionRealtime::publish_activity_summarized`
(`agent_session_activity`), and a `null` line clears it when the turn ends.
Admission and usage are against the session's owner (`AiFeature::AgentActivitySummary`,
non-billable); a session with no person owner gets none. The PostHog flag
`disable-agent-activity-summary` (`KILL_SWITCH_FLAG`), when on for the owner,
skips the turn before any model call; unset or unreadable, summaries run.

## Checks

- `cargo test -p agent_session` (`SQLX_OFFLINE` unset).

## Gotchas

- MCP credentials never enter the log. `Message`'s serialization applies
  `agent_fold::domain::log::redact_stored_frame`, which storage and every reader
  go through, and `LiveSessionLogWriter` also redacts the frame it holds. Older
  rows are not rewritten; readers that serialize `Message` redact them. The
  session's live server list (`attached_mcp_servers`) and the frame sent to the
  runtime keep them. A new
  server-to-runtime method is stored without params until it is added to
  `STORED_WHOLE_METHODS` in that module; only add methods whose params hold no
  credential.
- The session actor scrubs current MCP HTTP/SSE header values from inbound log
  frames before telemetry, handshake retention, and storage. Keep the machine's
  server list current when replacing MCP servers; outbound frames still need
  their configured headers.
- Persist `AcpReady` through the fenced session log before opening or restoring
  a session on an already-initialized shared runtime; MCP and model-gateway
  credentials remain revoked while the durable status is disconnected.
- The scheduler's routine-session operations (`domain/routines.rs`,
  `/internal/routine-sessions/*`) also serve routine drafts: `delete` removes
  a session the scheduler opened for its owner, a routine's run (source
  `routine`) or a draft's background session, and refuses any other;
  `activity` returns content-free counts (tool calls, turns).
- A background session (`AgentSession::is_background`, `SessionPurpose::Background`)
  is work the owner asked for that runs out of sight: source `user`, origin
  `requested` by the owner, `hidden`, opened from no message. A routine
  draft's session is one. The harness sends no
  notifications about it, and it is never named or retitled
  (`AdmittedAgentSessionNameGenerator`).

- What opened a session is an `agent_session_source` row, referenced by
  `agent_session.source_id` and written in the transaction that writes the session
  (`outbound/postgres/source.rs`). It holds references only, as
  `trigger_context::TriggerOrigin`. Null means unknown: a session older than this,
  an unclaimed warm session, or an older runtime. It describes a session; `source`
  and `visibility` decide what happens to it (only `is_background` and the
  owner's follow at creation also read the origin), and a runtime's claim never
  sets them.
  Whoever can view a session reads its origin: `AgentSessionResponse`, the SDK's
  `AgentSession.origin()`, and `ReadAgentSession`.
  The row's `depth` counts the agent sessions between the session and the
  first non-agent cause of its work: 0 when a person or a routine opened it,
  the acting session's depth plus one when an agent did from a recorded
  session, and 1 for an agent whose session was not recorded or a dispatch.
  An agent teammate's account counts as an agent: a session it causes, or one
  opened for it, is one deeper. The insert reads it from the acting session's
  own row, so it cannot disagree with the chain. Only `agent_trigger`'s
  teammate depth limit acts on it.
  `SessionLineageRepo` (`domain/lineage.rs`) reads the other way:
  `acting_session` gives a session's depth and its chain's root (from its own
  origin, `TriggerOrigin::chain_root`, else its owner), so `agent_trigger` can
  name it in `Lineage::Session`; `is_teammate` says whether an account is an
  agent teammate's.
- Where a session is shown is `agent_session.visibility` (`listed`,
  `unlisted`, `hidden`), set at creation and changed later only by warm
  claims and the DM-context backfill (`list_visibility.rs`).
  `hidden` replaces `list_hidden`. Never read or write
  `list_hidden`: until a later migration drops it, the
  `agent_session_hidden_sync` trigger keeps it in step for replicas on older
  code, and it must keep sorting before `agent_session_legacy_warm_write`
  (triggers fire in name order).

- Whether an in-process session's turns are billed is
  `agent_session.billing` (`SessionBilling`: `billable`, the default, or
  `non_billable`), set at creation from `OpenManagedSession` /
  `PrepareRoutineSession` and read at attach (`session_billing`). A
  non-billable session never claims a warm row, which is billable.
- `ReadAgentSession` bounds its response, not storage work: it folds the full
  effective history like the app. Raw log limits break replay and turn numbering;
  bounded reads need a persisted conversation projection or a fold-aware port.
- `agent_session.turn_state` is the fold's turn projected with each frame
  that changes it. A writer with no claim (`record_frame` for held tool
  calls, `mark_disconnected`) folds the log it read, so it appends through
  `create_projected_if_current`, which refuses once another writer stored a
  frame after that read; it then folds again. Otherwise a call settled as its
  turn fails writes back `running` over the actor's `failed`, and the session
  lists as working until its next turn.
- The row's fenced log writer, the Cursor projection and the checked
  unclaimed append (`create_projected_if_current`) all lock the session row
  `FOR UPDATE`; never add a second `NOWAIT` locker without
  checking them (see git history on `core/src/control.rs`).
- The search indexing lease (`SearchIndexingRepo::lock`) returns
  `GrantedLease::granted_at`, read from the database clock in the locking
  statement itself. search-processing sends it as the version of every write
  and delete it makes in the index, so it must stay one clock for all workers,
  never a process clock.
- `modified_at` is Agents/Home list recency. Bump it for user-visible work
  (`moves_session_list`: starting/running/stopping/blocked), metadata
  the viewer asked to change, and a warm claim (the session becomes its
  owner's then, not when the warm row was prepared). Do not bump it for a
  runtime's claim or release of the session, recovery, ACP session id, or
  system events (`acp_ready`, `disconnected`).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`

- The activity route requires session view access, including for rows affecting other entities; its optional invocation filter stays scoped to the session.
- No session opens for a bot bound to an agent teammate's computer
  (`BotFacts::on_team_agent_computer`): `persona_for_owner` and a runtime's
  external create refuse it with `TeamAgentComputer` (409).
- `RuntimeSessionLookup` resolves ACP ids for a supplied bot set, skipping archived sessions and flagging dormant ones; runtime wiring obtains assignments through the bots port.
- Structured session activity additionally requires current access for CRM records, including acting-user bot credentials. Preserve the raw cursor when filtering denied rows; saved transcript text remains a received snapshot.
