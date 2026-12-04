# agent_harness

## What it is

Part of agent sessions: orchestrates sandboxed coding-agent sessions end to
end — provisioning containers, speaking to each coding-agent runtime
(Cursor, Codex), routing triggers to a session, and relaying ACP traffic
between the sandbox and the rest of the product.

## Start here

- `src/domain/service.rs` + `src/domain/ports.rs`: the harness service and
  the ports every runtime/container provider implements.
- `src/domain/model/coding_preferences/`: workflows injected into coding
  sessions (create-tasks, open-pull-requests). Task mentions use the lexical
  `<m-document-mention>` chip.
- `src/domain/codex.rs`: per-runtime session setup.
- `src/outbound/sidecar.rs` + `sidecar_pump.rs`: the container sidecar
  transport that speaks `agent_runtime_protocol`.
- `src/outbound/containers.rs` / `managed_containers.rs`: container
  provisioning.
- `src/outbound/cursor/manager.rs`: compose Cursor sessions, including public
  prompt-image fetching through the `cursor_cloud_agents` image-fetcher port.
- `src/domain/trigger_router.rs`: routes an incoming trigger to a session.
- `src/domain/runtime_closed.rs`: the turn observer that hands a runtime's
  `_session/closed` (a deliberate close, never a disconnect) to auto-archive.
- `src/inbound/kafka.rs`: trigger ingestion.
- `src/domain/mode_choice.rs` + `src/inbound/mode_choice.rs`: the agent
  composer's Auto mode, `POST /agent-mode-choice`, which asks Clef Flash
  (`jev`) whether a prompt goes to a chat or a coding agent.

## Scope

- Owns: session lifecycle orchestration, container provisioning, runtime
  selection, MCP/tool-approval wiring for sandboxed sessions.
- Not here: session state/persistence → `agent_session`; credential
  stamping for sandbox egress → `agent_egress`; the ACP wire protocol →
  `agent_runtime_protocol`.

## Boundaries

- Depends on: `agent_session`, `agent_egress`, `agent_runtime_protocol`,
  `agent_trigger`, `ai_billing`, `jev`.
- Used by: `agent_harness_service` (its sole host).

## Recipes

- Add a new runtime: `src/domain/<runtime>.rs` (session setup) →
  `src/outbound/<runtime>.rs` (adapter) → `src/domain/service.rs` (dispatch)
  → `src/inbound/capability_discovery.rs` if it needs discovery.
- Add a trigger source: `crates/agent_trigger` (context) →
  `src/domain/trigger_router.rs` → `src/inbound/kafka.rs`.

External runtimes receive the session's configured MCP selection when binding.
`outbound/egress.rs` lists it from `connectors::McpConnectionsService`
(`connections(owner).scoped(selection).destinations()`): under
`OwnerConnections` every app and custom server the owner can use (a native
server several overlaid apps share once, under the first), under
`Selected` exactly the selected apps, connected or not, so an unconnected one
answers with a connect prompt. Every app, overlaid ones included, is
advertised by its app slug. The `app.connected` resume check
(`outbound/connected_apps.rs`) reads the same service's `status`. Never
filter connections by source, flag or `enabled` here.

A wake the owner's own action caused acts for the owner, as a `Program`
turn (their access, never their word), so its calls are not held for their
approval (`domain/owner_wakes.rs` `wake_authority`, called from
`stage_notifications`' `continuing_owner`). Those events: connecting an app
(`app.connected`), deciding a review (`review.decided`, `review.settled`, with
`by` the owner; an import's settlement uses its review's decision), and a plan
of the owner's workspace finishing for their review (`import.planned`). Each
must answer a connect card (`<m-connect-app>` in a turn's last prose) or review
raised by a turn that acted for the owner (prompted for them, by them or by a
program running for them, or a wake that met this rule), with only such turns
since. A review traces to the turn that was running when it was created
(`ReviewRecord::turn_id`, read from the session) through the `ReviewOrigins`
port (`with_review_origins`, implemented in `agent_harness_service`); an
untraceable or unreadable review grants nothing. Other owner-caused wakes are
passed over: they neither raise anything nor break the chain. Anything else
(another person's or a bot's turn, any other system turn, a mixed batch) breaks
it, and a wake answering something raised before the break acts for nobody.
Every decision logs its `reason`. `recorded_turns` supplies the turns, with
each prompt's attached `notifications`.
Use `external_mcp_servers` to preserve the host-reachable egress URL override.

A bind of an external session first asks a live runtime for the token its
running agent holds
(`RuntimeConnections::session_credential`, ACP `_session/credential`, asked
before `bind` so the unattached session cannot hold the handshake it waits on;
ensures the connection's shared `initialize` ran and sends the request only
when `initialize` advertised `macro.dev/sessionCredential`, 5 s bound) and
restores it with `egress.restore` when `SessionToken::matches_hash` (constant
time) matches the stored hash; otherwise it provisions and stores a new one and
clears `agent_session.runtime_credential_stale`
(`service/deliver.rs` `external_egress`). Never record the token: the
`external_egress` span carries only `credential_presented`/`_matched` and
`restored|provisioned`. A runtime's `_session/credential_stale` reaches
`SessionTurnObserver::runtime_credential` and runs as
`HarnessCommand::RuntimeCredential` on the session's worker, which sets that
column (shown in the session and macrod's Sessions tab).

External chat replies use `domain/service/external_replies.rs` and the
`agent_external_replies` journal. Macrod sends the triggering message ID as the
control action ID; the harness joins that completion to its authorized reply
origin, regardless of arrival order. Recovery reads terminal results from the
original durable action history when an observer callback was lost, including
turns hidden by a later session load, and retries message updates
without re-prompting. Keep deduplication inside the serialized command worker.
Remember successful announcements. After 24 hours, recover replies without a
persisted completion at most hourly, preserving late answers after lost callbacks.
Persisted completions bypass this backoff; direct completion handling is immediate.
Conversation and external reply reconciliation admit the message parent through
`SessionAnnouncer::with_write_admission` before claiming a journal lease, then
recheck the durable parent under that lease. That admission limits reply work
per parent (four at a time) under a key of its own, so the leases, which each
keep a pool connection, stay bounded; it is not the parent's write admission.
Reply work can last seconds (a conversation bootstrap starts its session under
it), and holding write slots that long would turn away people writing in the
same channel. Each message write inside takes the parent's write permit for its
own transaction; the database lease still prevents duplicate replies across
replicas. Either admission failing is `ReplyBusy`, which keeps the durable
reply or prompt pending for recovery with its reserved IDs rather than marking
it failed; other parents remain independent.

External runtimes pass container preflight without a managed provider; only
managed runtimes require provider account setup.

Prompts to an external runtime pass `authorize_runtime` when accepted and
`runtime_refusal` again when they dispatch, so a prompt queued before access was
removed never runs: `RuntimeAccessFacts::may_run` requires a coding agent's
prompter to have access and a resident's (a bound non-coding agent's) owner to
have access (`agent_owner_can_run` in SQL), so removing access shuts a resident
down without touching its binding. A turn nobody prompted runs on the agent
owner's access. A refused prompt fails its conversation turn, publishes
`command_rejected` with code `no_runtime_access`, and posts the reason into the
conversation it came from as a `ReplyOutcome::Refused` reply under an id derived
from the action, so redelivery finds the same message. The session API answers
it with a 403 whose JSON `code` is `no_runtime_access`.

External runtimes bind sessions lazily. On each dial `RuntimeRegistry` has the
connection run `initialize` (shared with every session through its handshake)
and ACP `session/list`, and `AgentHarnessService::reattach_live_sessions` runs
`HarnessCommand::Reattach` for the listed sessions bound to that harness,
restoring each (`session/load` or `session/resume`) without a prompt, then
dispatching whatever its durable queue still holds when no turn is running;
archived and managed sessions are skipped, and so are sessions already attached on
the runtime's current connection. A session whose actor is still on the socket the
redial displaced (each `RuntimeConnection` has a `RuntimeConnectionId`, which its
sessions' attachments carry) is closed first, waiting for its `disconnected` frame,
then attached to the new connection. A dial always restores sessions
with a command in flight here, an unfinished turn (`has_unfinished_turn`: open, or
open when the session disconnected, from `agent_session.turn_interrupted`), or a
durable queue, however many; it fills the rest of `MAX_EAGER_PER_DIAL` (50) with
sessions active in the last hour (`modified_at`, or the listing's `updatedAt`),
most recent first. Recent sessions beyond the cap, and idle ones, bind on their
next prompt or delivery (`service/reattach.rs`). Every dial on a replica shares `REATTACH_CONCURRENCY`
permits, each held until the session's `session/load` or `session/resume`
finishes; a harness dialing again stops its previous dial from starting more.
Permanent errors are not retried; others are, with jittered backoff, while the
runtime stays connected. A session whose load keeps failing stays disconnected
with its turn unfinished, so every dial tries it again (three attempts, under a
permit). The `agent.runtime.reattach` span counts eager, lazy, capped (recent but
left lazy by the cap), required (restored past any cap), dormant, skipped,
failed and abandoned sessions and retries. macrod's herdr-acp lists
native sessions whose Herdr agent still runs, each with `updatedAt` from its
transcript's last write, so a session worked on in its Herdr pane within the
hour is restored at dial time.

`HarnessBindings::sessions_on_harness` resolves a dial's listed sessions in one
query: archived ones are dropped, and dormant ones (`ListedSessions::dormant`:
no `modified_at` or log activity for `DORMANT_AFTER`, 7 days, never the
listing's `updatedAt`, and no unfinished or interrupted turn, queued prompt,
pending tool approval, undelivered notification or current conversation) are
only counted. A dial does no per-session work for them and nothing is stored;
their next prompt or delivery reconnects them like any lazy session. Dormancy
is invisible to users. A per-runtime cap on live sessions counts
`ListedSessions::live` only.

The fan-out cap holds agent teammates' chains only. A session caused by an
action (`TriggerOrigin::caused_by_action`: a mention, a task assignment, a
project's inherited assignment, or a dispatch) whose chain root
(`TriggerOrigin::chain_root`) is a teammate's account (a `team_agents` row)
runs a turn only while that teammate holds fewer than `MAX_LIVE_FANOUT` (3)
such sessions running (`domain/fanout.rs`, `service/fanout.rs`). Sessions in a
chain a person or a routine started, and sessions anyone asks for directly
(the composer, the create API, a conversation), never claim a slot; that
includes a teammate's own coding workers, which its runtime caps.
`dispatch_next` claims a slot from `FanoutSlots` (`outbound/fanout_slots.rs`,
`agent_session_fanout_slot`, keyed by the teammate) before it takes the next
queued action; a session that gets none keeps its queue, durable and visible,
and waits in line behind older waiters. A claimed slot counts until its
session releases it; past `CLAIM_GRACE_SECONDS` (5 minutes, longer than a cold
start) only while its projected turn state is `starting`, `running` or
`stopping`, so a slot a stopped replica abandoned stops counting. Claims for
one teammate are serialized by an advisory lock. The host runs
`wake_waiting_sessions` every 5 seconds, which sends
`HarnessCommand::DispatchWaiting` to each teammate's oldest waiters, as many
as it has slots free; each claims again on its own worker, and one teammate's
failure does not stop the others' wakes. A session whose queue empties
releases its slot, or its place in line; so does an archived one, and
archived waiters are skipped by the line and the sweep. A woken session whose
dispatch fails gives back a slot it claimed and goes to the back of the line,
due again a minute later (`RETRY_AFTER_SECONDS`), so one that keeps failing
neither holds a slot nor is retried every round. The slot store is
required: until the host calls `with_fanout`, a session that might be held
fails to dispatch. The gate is at dispatch: a managed sandbox is still
provisioned when its session opens; every turn of a held session counts, a
person's follow-ups included; and a notification turn, or a blocked turn that
resumes, runs without a claim. Search the `agent.fanout.admit` span's
`agent.fanout.outcome` (`not_held`, `running`, `waiting`) and
`agent.fanout.sweep`.

Each session's commands run one at a time on its command worker
(`service/queue.rs`). After `WORKER_IDLE_TIMEOUT` with nothing queued, the
worker tries to release its session (`service/idle.rs`) and exits only when
nothing is left to free (`IdleRelease::holds_nothing`: released, or another
runtime's session, such as Cursor, a sandboxed coder or an external (macrod)
runtime, whose queue copy and `hydrated` mark are forgotten too); a session
still held keeps its worker, which tries again.
A try that replayed the log and kept the session, or failed, pushes the next
one out to twice, four times, then every sixteen times the timeout
(`idle_wait`, `IdleRelease::backs_off`), because each such try replays the
whole log; a try that found work open (a running turn, a busy actor) does not,
so the session is tried again at the plain timeout. The PostHog kill switch
`disable-agent-idle-release-retry` (`IDLE_RELEASE_NO_RETRY_FLAG`, read for the
session's owner) turns retries off: the worker tries once and exits. A worker also exits with
the session it deletes. Both remove its map entry through `retire_worker`;
commands are sent under the same entry lock, so one racing the exit either
keeps the worker or starts a new one. A try silently releases a quiet session
(nothing admitted in `busy`, empty queue, no notification batch) whose runtime
says the release is lossless (`ContainerManager::idle_release_is_lossless`:
the in-process manager compares its live state with what the log rebuilds). A
session whose row is gone has nothing left to keep and is released. An in-process
session's actor attached here goes through
`AgentSessionService::release_session`, never `close_session`: no
`disconnected` frame, no `SessionStopped`, no lifecycle event or webhook, its
claim given back under its own fence. Then `ContainerManager::release_idle`
drops this process's runtime state, and the queue copy and `hydrated` mark are
forgotten. The next command finds no actor and resumes from the log. Unclaimed
warm sessions never get a worker, so they stay warm until
`reap_warm_sessions` expires and deletes them. The `agent.session.idle_release`
span's `outcome` names where a release stopped.

Durable system events use the `agent_session` outbox, distinct from the user
push notifications planned in `domain/notifications.rs`. The serialized session
worker drains waking batches after a turn; quiet batches join a real prompt.
Recovery reconciles the original action before rebinding/retrying, preserves
prompter authority, and waits for a running invocation instead of re-prompting.
Attach notifications before claiming the conversation journal, so a recovered
running batch leaves the next real message queued. Recovery retains one drain
future per session and waits at most two seconds per sweep; lease renewals and
other sessions continue after a slow drain or an individual renewal error.
Keep duplicate-completion suppression bounded to recent actions.
Advance the bounded discovery cursor even when a session is busy or unreachable;
wrap after its final page so those sessions cannot starve later ones.
Reconcile active leases against terminal log evidence too: an observer can miss a
completion during takeover. Previously bound quiet attempts reconcile before new
wakes; interrupted quiet batches return to the next real prompt.

`RuntimeRegistry::computer_control` forwards typed computer commands to the
local live connection, returning `None` when another replica owns it. The
service composition owns cross-replica carriage and request deadlines.

Each dial costs a replica a handshake, `session/list` and a reattach, so
`inbound/runtime_gateway.rs` gives every authenticated harness a per-replica,
in-memory `DialBudget` (6 dials a minute, as a burst or one every 10 s) and
refuses the rest before the upgrade with `429` and `Retry-After`. Refusals warn
and set `agent.runtime.dial_outcome:rate_limited` on the `agent.runtime.dial`
span. macrod treats a 429 as retryable on its own exponential backoff
(1 s doubling to 30 s) and does not read `Retry-After`.

Harness presence is per connection, because a runtime's redial can land on a
different replica than the socket it replaced, and a stalled replica can notice
that socket's end long after. `RuntimeRegistry` mints a `RuntimeConnectionId` per
dial and reports it to `HarnessPresence`; a close removes only its own row, and
each replica renews the leases of what it holds, so a crash reads offline within
the lease. A renewal that restores the row of a connection the registry no
longer holds (it closed after the renewal's snapshot) closes it again through
`HarnessPresence::disconnected`, so a Macro computer still gets its disconnect.
To debug a harness in Datadog, search `@harness:<id>` for
`@telemetry_event:(harness_runtime_connected OR harness_runtime_disconnected OR
harness_runtime_lease_restored OR harness_runtime_lease_restore_undone)`: each
carries `connection`, all but the undo carry `replica` (the undo's own close
follows as a `harness_runtime_disconnected` that does, in the same trace), and a disconnect's
`other_live_connections` above 0 is a stale close that changed nothing. A
restore just before a connection's `harness_runtime_connected` is a renewal
that beat the attach write, and harmless. Each renewal is one trace: a
`harness.registry.renew` span (`connections`, `restored`, `undone`) around the
adapter's `harness.presence.renew` (`replica`, `renewed`, `restored`, `error`),
with each undo's `harness.presence.disconnected` under it.
When recording a dial bound an agent (`HarnessPresence::connected` returns
`ConnectionRecorded::AgentBound`: a Macro computer gets its first agent on its
first connect), the registry sends the runtime `ToRuntimeMessage::AgentsChanged`,
and macrod re-reads its agents and reopens its trigger stream at once instead
of at its next poll. It goes only to a runtime that listed `agents-changed` in
the `x-macro-runtime-accepts` dial header (`RuntimeAccepts`, read by
`inbound/runtime_gateway.rs`), so older runtimes never see it. Presence
gets the `RuntimeAccepts` too: a Macro computer's macrod that doesn't list
`apply-agent` can't take `ToRuntimeMessage::ApplyAgent`, so an agent
teammate's computer fails its start at once (hosted_runtimes
`Failure::AgentUnsupported`). An `ApplyAgent` keeps
`MACRO_BROWSER_NETWORK_KEY` (the computer's browser network key) only for a
runtime that listed `browser-network-key`, which macrod does only on an image
that installs it apart from the agent's environment
(`/etc/macro-box/keeps-browser-network-key`); any other gets the
environment without it (`RuntimeRegistry::apply_agent`), so an older image
never hands it to its agent, and its browser browses directly.

Only directly authenticated users with edit access may answer ACP permissions or
elicitations (`agent_session::ControlEvent::authorized`). Agent runs may deny or
cancel held tool calls, but cannot approve or approve and remember them; the
HTTP boundary refuses any program (`macro_authorization::is_program_run`:
agent or routine attribution, or the execution header).

## Checks

- `cargo nextest run -p agent_harness --lib --test-threads=2` (`SQLX_OFFLINE`
  unset). Use CI's process isolation for the full database-backed suite so each
  test has its own process and runtime.

## Gotchas

- A `MessageError::Contended` prompt-context read is retryable like a repository
  failure; never classify it as a deleted or forbidden origin.
- A session's first prompt carries static files from the mentioning message
  and the rest of its thread (mention first, then root and replies), capped
  at 8 and deduped by file id; follow-ups carry only their own files.
  Background channel messages are not attached. `trigger_router` fills each
  context attachment's `url` from `StaticFileLinks`, and `<m-agent-context>`
  lists them per message; ACP `resource_link`s are what vision models fetch.
- Every composed prompt's `<m-agent-context>` opens with `<you>`, the
  session bot's name and handle, so the agent can tell a message naming it
  from one naming someone else.
- Every composed prompt's `<m-agent-context>` states `<current_time>` in the
  sender's (else owner's) time zone, via the `UserTimeZones` port over
  `calendar_events`' resolver (their calendar settings' default, else their
  primary calendar's), or UTC when unknown. Models have no other source
  for the date, so never drop it from a composition path.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
