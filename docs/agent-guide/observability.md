# Correlating UI Actions to Traces and Logs (Grafana MCP)

The local stack ships an LGTM sidecar; the Grafana MCP server exposes it. Datasource UIDs:
`tempo`, `loki`, `prometheus`, `pyroscope` (confirm with `list_datasources`).

## The trace for the thing you just did (deterministic)

When browser telemetry is enabled, traced frontend requests to the backend proxy
carry a W3C `traceparent` header. That trace ID is the join key:

1. Perform the UI action.
2. `list_network_requests` (resourceTypes xhr/fetch) → find the mutating request, e.g.
   `POST /dss/documents/create_task`.
3. `get_network_request` with its reqid → read
   `traceparent: 00-<trace_id>-<span_id>-01` from the request headers.
4. `tempo_get-trace` with `trace_id` and `datasourceUid: "tempo"`.

Expected shape today: a `web-app` CLIENT span (`http POST /dss/...`, attributes include
`usr.id`) parenting one Rust SERVER span (`http.request` from `macro_tower_layers`, with
`http.route`, `url.path`, `http.response.status_code`, `latency_ms`, `request.id`).

Secondary key: the HTTP response header `x-request-id` equals the server span's `request.id`
attribute.

## VNC viewer attempts

Find `computer.screen.connect` by `screen.journey.id` and compare
`screen.connect_generation` across reconnects. The browser's `screen.attempt`
retains the retry counter used for backoff. The span records `screen.terminal_stage`
and `screen.close_reason` once, at the first decoded frame or when setup ends.
Use the ticket trace to find the corresponding `computer.screen.session` relay
span. Its `screen.relay.stage` and `screen.relay.close_reason` identify guest
or socket failures. An `aborted` relay stopped before its task recorded an
ordinary end. `screen.bytes_written` counts binary bytes after a
successful socket write. The `computer.screen.tunnel` child identifies the
guest image and the relay or input role. The session's
`macrod.connection.epoch` identifies a runtime connection observed on that
harness replica.

## Finding traces without a reqid (TraceQL)

- Discover services: `tempo_get-attribute-values` on `resource.service.name`.
- Discover attribute names: `tempo_get-attribute-names`.
- Search: `tempo_traceql-search` with e.g.
  `{ span.url.path = "/documents/create_task" && resource.service.name = "document_storage_service" }`
  (add `start`/`end` RFC3339 to narrow; default window is 1h). Note CORS preflights create
  separate tiny traces for the same path — prefer the trace whose root is `web-app`.

URL prefix → service mapping: `/dss/*` → document_storage_service,
`/unfurl/*` → unfurl_service, `/cognition/*`, `/scheduled-action/*`, `/preview/*`, and `/mcp/*` → agent_harness_service,
`/auth/*` → authentication_service, `/email/*` → email_service. Frontend OTel
exports to `/i/otlp/v1/{traces,logs}`.

The local Caddy proxy preserves cognition, scheduling, preview, and MCP prefixes.
It strips most other service prefixes, so their `span.url.path` is unprefixed locally. The deployed gateway ALB does **not** strip `/dss`, `/unfurl`, or
`/auth` — those services serve the same routes at both `/` and the prefix — so in
dev and prod `span.url.path` includes the prefix. Query both forms when a search
comes back empty.

## Logs (Loki)

Only two stream labels exist: `service_name`, `deployment_environment`. Example:
`query_loki_logs` with `{service_name="document_storage_service"}`. Events emitted inside a
span carry `trace_id`/`span_id` as structured metadata (not labels), so the join works both
ways: filter logs by a known trace with
`{service_name="X"} | trace_id="<id>"`, or read `trace_id` off an error line and
`tempo_get-trace` it. Events emitted outside any span (startup, background loops) have no
trace context — timestamps + service are the only join for those.

## Known gaps (verified 2026-08-31, local)

- `agent_harness_service` emits logs but **no traces at all**; requests to its cognition
  routes (such as `POST /cognition/structured-completion`) produce a trace containing only the
  browser client span — the cognition HTTP server layer emits no server span, so the work
  behind them (tools, model calls) is invisible in Tempo.
- The cognition surface in `agent_harness_service` emits orphaned single-span traces (`add_subtoolset`) and giant
  "root span not yet received" traces made of repeated 10-second spans (a polling loop traced
  per-iteration under a never-ending root).
- Server traces are shallow: `http.request` spans have no child spans (no DB, S3, or
  inter-service client spans), so a trace tells you the route and latency but not why.
- Log lines from events outside spans (startup, pollers) have no trace_id; in-span events do
  (structured metadata), so prefer erroring *handlers* as log entry points.
- Most frontend spans stop at the fetch: websocket-delivered results such as AI edits
  applying and message fan-out remain untraced. Call joining and sharing now have
  user-action traces; see below.
- `email_service` wraps its routes in tower-http's default `TraceLayer`, not
  `macro_tower_layers`. Its request span is DEBUG level, below the INFO trace
  filter. The span also ignores `traceparent`, so browser traces of email_service
  requests end at the `http` client span. The gap is read from the code and not
  yet confirmed in Tempo.

## Account WebSocket sessions

Search for `{ name="auth.session_websockets.activate" }` after signing in.
`user.id_hash` is SHA-256 of the Macro user ID; this trace suppresses automatic
raw user-ID enrichment because Macro IDs can contain email addresses. No socket
URLs, tokens, close reasons, or raw credential errors are recorded.

Gateway and storage child spans share that activation trace. `ws.service`
identifies the socket. `auth.session_socket.resolve_url` measures authorization
and URL resolution; `auth.session_socket.handshake` measures the upgrade. Their
`auth.session_socket.connect` parent ends on connection, failure, or cancellation.
`auth.session_socket.retry` records retry count and backoff milliseconds;
`auth.session_socket.close` distinguishes disconnects from session teardown.
Activation ends promptly rather than staying open for the whole login; later
retries and closure remain children of its trace.

Auth-refresh HTTP requests started during URL resolution inherit its trace
context. Browser WebSocket upgrades cannot send custom trace headers, and these
account backends do not currently consume trace-context query parameters, so
upgrade server spans are not yet joined to this browser trace. Verify browser
phases separately rather than assuming end-to-end upgrade correlation.

## Call joining

Click **Start call** on `/app/meet/new` or **Join call** on a shared meeting's
setup screen. Search Tempo for `{ name="meeting.join" }`. One browser trace
covers an accepted button press through connection or failure:

| Span | What it measures |
| --- | --- |
| `meeting.join.previous_session` | Waiting for previous session cleanup. |
| `meeting.join.create` | Preparing the meeting link for a new call; absent for shared-link joins. |
| `meeting.join.credentials` | Requesting join credentials, including backend room allocation. |
| `meeting.join.connect` | Connecting the browser call session after receiving credentials. |

The root records `meeting.join.kind` (`create` or `join`), guest status,
microphone/camera preferences, `call.id` once credentials arrive, and
`meeting.join.outcome` (`connected`, `failed`, `cancelled`, or `already_in_call`).
Its duration excludes setup-page loading and completion of background media
setup. The `call.media.setup` child continues after the join root ends; inspect
its per-device children for capture and publishing failures. Earlier waiting-room
captures correlate through `meeting.setup.id`, and the join records final device
access states. See [browser call diagnostics](calls.md#browser-call-diagnostics)
for fields, failure interpretation, and verification.
Never add share tokens or RTC credentials to trace attributes or errors.

The HTTP requests can have separate trace IDs across asynchronous mutation
boundaries. Capture each request's `traceparent` as described above and inspect
the backend trace as well. For the join request, compare `create_room`,
`prepare_meeting_call`, and `join_invitation`; `start_meeting_media` runs in the
background and must not be added to the time spent waiting for credentials. Channel
calls similarly launch `start_channel_call` for recording, transcription, and
recipient notifications; these run concurrently outside the token response path.
A slow recorder or push provider should not hold the creator on Connecting.

## Sharing

Press **Share** or **Retry** in `Share N items` for selected rows (see
[Entity action dialogs](navigation.md#entity-action-dialogs)). Search Tempo for
`{ name="share.submit" }`; `{ name="share.submit" && span.entity.ids = "<item id>" }`
finds the shares of one item, and `{ span.message.id = "<message id>" }` the
share that sent one message. An item's own Share dialog traces separately, as
`share.forward` with a `share.deliver` per recipient. Each press is one browser
trace:

| Span | What it measures |
| --- | --- |
| `share.submit` | One attempt across every recipient. |
| `share.target` | One recipient or channel: finding its channel, sending its message, and granting access. |
| `share.find_channel` | Finding or creating the direct message or group for people, around `http POST /dss/channels/get_or_create_dm` or `get_or_create_private`. |
| `share.send_message` | One message, around `http POST /dss/messages/channel/<channel.id>`. |
| `http …` under `share.target` | One channel access grant, such as `http PATCH /dss/documents/<id>`. A grant for a document, folder, chat, or email thread is an `entity.update_share_policy` span (`entity.type`, `entity.id`) around the `UpdateEntitySharePolicies` mutation instead. |

Each `http …` span continues into the backend trace. The root records
`share.location` (`bulk_share`), `entity.ids`, the `share.items` and `share.targets` counts,
`share.retry` for a press after a partial share, and the outcome
(`share.complete`, `share.retryable`). Each `share.target` records
`channel.id`, its planned `share.messages` and `share.pending_grants`,
`share.recipients` when it finds or creates a direct message or group,
`share.sent`, and `share.grant_errors`. Each `share.send_message` records
`message.id`, the id the server stores the message under, and its
`share.items`. When no channel resolves or a message is not sent, that phase
and its target are marked failed; the root is marked failed when a recipient's
work throws. Never add item names, message text, or recipient emails to these
spans.

With bearer-token auth, each request waits for a token first and lands in a
separate trace. Match those by `channel.id` in `/messages/channel/<channel.id>`,
the item id in the grant path, and time.

The `Current access` card's Remove, Turn off, `Restrict N items`, and
`Try again` each make one `share.bulk_access` trace, found by
`{ name="share.bulk_access" && span.entity.ids = "<item id>" }`:

| Span | What it measures |
| --- | --- |
| `share.bulk_access` | One change across the selected items, as a `beginInteraction` root. Records `share.action` (`remove`, `link-off`, `team-off`, `restrict`), `entity.ids`, `share.items`, `share.retry`, `share.changed`, and `share.failed`. |
| `share.bulk_access.item` | One item's writes: one policy request for its channels, link, and team access, with further requests for every 100 channels past the first 100 (an `entity.update_share_policy` span for documents, folders, chats, email threads, and calls) and one grant request per person, except on a document whose link turns off, where the policy request removes them. Before that policy request it reads the document's direct grants again and records `share.people_added`; anyone added since the card read them leaves the item unchanged, failed as `changed`. Records `entity.id`, `entity.type`, `share.channels`, `share.people` (how many people the plan removes from direct access), `share.link_off`, and `share.team_off`; marked failed with the error kind, and `share.partly` when some of its writes went through first. |
| `share.bulk_access.refresh` | Cancelling reads that started before the writes, reading the items' access again, then refreshing open Share buttons, so the card and each item's Share dialog show the result. |

## Email From switch

The composer's From switch moves a saved draft to an inbox on another account.
Search Tempo for `{ name="email.draft_transfer" }`. One browser trace covers the
move:

| Span | What it measures |
| --- | --- |
| `email.draft_transfer.save` | The save before the move. A retry of an unanswered move skips it. |
| `email.draft_transfer.request` | The transfer until the server commits or refuses it. `email.draft_transfer.committed_by` is `response` or `recovery`. |
| `email.draft_transfer.recover` | The recovery request after the transfer request failed or lost its response. |
| `email.draft_transfer.refresh` | The detached refresh of both threads' caches. It can end after the root. |

The root's attributes use the `email.draft_transfer.` prefix. They are
`draft_id`, `operation_id`, `source_inbox_id`, `destination_inbox_id`,
`destination_provider`, `attachment_count`, `retry`, and `outcome`. The outcome
is `moved`, `aborted`, `failed`, `rejected`, or `skipped`. Aborted and failed
moves are errors. A rejection is not an error. It adds `rejection`, which is
`pending_other_inbox`, `attachment_limit`, or `unconfirmed_draft`. A retry shares
the first attempt's `operation_id`, so search by it to join attempts across
traces. Errors carry fixed messages. Never add addresses, subjects, bodies, or
file names. The `http POST` spans carry `traceparent`, but email_service does not
join the trace yet (see known gaps).

## Email Focus live updates

Search Tempo for `{ name="email_focus.classify" && span.thread_id="<id>" }`. One
trace covers an email event from its Kafka publish to the browser's read:

| Span | What it measures |
| --- | --- |
| `kafka.process` | One `macro.email` event in the `email-focus` group, until its classification ends. |
| `email_focus.queue` | The wait for the thread's turn: mail for a thread being classified runs after that call. `event_age_ms` is the time from publish to receipt, which includes any time the consumer stopped reading because every slot was busy. A sent message queues a second one, with `link_id` instead of `thread_id`, for its recheck. |
| `email_focus.owner_wrote` | The owner's send making due the checks of threads from the people written to (`recipients`, `rechecked`), after its own `email_focus.queue` under the same `kafka.process`. The next sweep that covers them reads them again. |
| `email_focus.classify` | One classification: `classify_thread`, with its mail reads, `jev.evaluate`, and `save`. `outcome` is `classified`, `redecided`, `up_to_date`, `missing`, `not_signal`, `not_enabled`, `unavailable`, `rejected`, or `failed`. `event_age_ms` is the time from publish to the end. |
| `email_focus.notify` | One push to an inbox's readers, under the newest classification it covers. `coalesced` counts the classifications it covers, and 0 marks the repeat for the replica. `delivered` counts the websockets that got it. |
| `connection_gateway.websocket_send` | The frame leaving the gateway. |
| `email.focus.refresh` | The browser's read after a push, joined through the push's `traceparent`. A read after a reconnect starts its own trace. `email.focus.threads` is the list's size. |

Backfills have their own traces. Every minute `email_focus.enrollment_scan`
reads each connected inbox's place in the rollout (`inboxes`, `enrolled`,
`unknown`). An enrolled inbox not yet filled gets `email_focus.backfill`
(`link_id`, `candidates`, `classified`, `stopped_early`) twice: its last 3
days, then the window (only the window after a restart if the first pass was
done; each finished pass is kept in `email_focus_inboxes`), with a
`classify_thread` child per thread (its mail reads, `jev.evaluate` and `save`). The log line
"focus backfill pass finished" carries `pass`, `waited_secs` (found to started),
`took_secs` and `since_found_secs`, the time from being found to the pass's end.

The rollout's numbers are CloudWatch metrics, not spans: the worker publishes
`Macro/EmailFocus` once a minute under `email_focus.metrics_publish`, whose log
line "focus usage this minute" carries that minute's tokens and dollars. The
**Email Focus rollout** Grafana dashboard draws them; see
[the runbook](../runbooks/email-focus.md).

## Email thread opens

An open thread, from Mail, a reference in a message or a link, is the routed
view's flow (`view.mail-thread` in Mail). Its `email.thread` phase lasts until
the first page of messages loads. Inside it, `email.thread.identity` is the wait
for the local cache to say whether the route is an unsynced local draft; the
thread request starts only after that answer. Both carry `email.thread_id`.

When the cache has not answered within a second, or the lookup fails, the
thread is read from the server without storing the answer, and an
always-exported `email.thread.identity_fallback` span records
`email.thread_id`, `email.thread.identity_fallback_reason` (`timeout` or
`error`) and `email.thread.identity_wait_ms`. Search Tempo for
`{ name="email.thread.identity_fallback" }` to find opens a slow or stalled
cache held up. The span joins the view's trace when that trace is sampled, and
starts its own otherwise.

## Contact searches

Contact pickers read directory pages as they scroll, and read on by themselves
past pages that list nothing new. Search for `{ name="contacts.search" }`
(Datadog `resource_name:contacts.search`). One span covers one search, from its
first page read to the page that ended it, with each `contacts.read_window`
read as a child; server reads continue into the `contacts.graphql.page` span of
`cloud-storage-service`.

`contacts.search` records `contacts.mode`, `contacts.query_length`,
`contacts.source` (`cache` or `server`, from the first page), `contacts.pages`,
`contacts.server_pages`, `contacts.server_ms` (time in server reads),
`contacts.failed_pages`, `contacts.empty_pages` (pages that listed no new
eligible row), `contacts.max_empty_run` and `contacts.max_empty_run_ms` (the
longest run of them), `contacts.listed`, `contacts.elapsed_ms`,
`contacts.reached_end`, and `contacts.outcome` (`end`, `bound` at 500 rows,
`changed` for a new query, `closed`). The span ends when its last page lands, so
time a picker stays open afterwards is not counted. Reading the same input again
after a search ended, as a reopened picker or a re-read after a contact change
does, starts a new span with `contacts.repeat` true. Never add the query text.

A `contacts.read_window` answered by the server (`contacts.source` `server`,
a tab without a usable local cache) has a `contacts.read_server_window` child.
On the first page of a typed search it has up to two more, read in parallel:
`contacts.read_server_exact`, the server's exact-name search (never for text
that holds an `@`), and `contacts.read_server_named`, the lookup by ID of the
viewer's teammates or of the one person a whole typed address identifies. Each
has its own `graphql.transport` request, with one exception: a teammate lookup
equal to one still in flight, as the previous keystroke's is, shares that
request, so its span has none under it and the request sits in the trace of the
search that started it. The window records `contacts.named_exact_count` and
`contacts.named_word_start_count`, how many of the listed people the text
names, `contacts.named_failed` when one of the extra reads failed, and
`contacts.named_late` when one had not answered within its budget; either way
the page was listed without the people that read would have added.

## Agent sessions

A session's lifetime is reconstructable from these spans. All of them carry
`agent.session.id` — the Macro session UUID, and only ever that. The ACP-local
session name (`cursor-acp-1`) is `agent.acp.session_id`; the two are different
identifier spaces and must not be confused.

| Span | Answers |
| --- | --- |
| `agent.turn` | Did a Cursor turn run, and how did it end? `agent.turn.stop_reason` / `agent.turn.outcome`, plus `cursor.agent.id` / `cursor.run.id`. `agent.turn.gate_wait_ms` is time spent waiting behind a mirror of a run started from cursor.com before the turn could begin. |
| `agent.session.background` | The per-session task that mirrors cursor.com and reaps idle pipes. Every `cursor.run.ingest` a mirror runs sits under it, which is what makes a mirrored run searchable by Macro session id. |
| `cursor.run.poll` | Is a turn still alive? One per poll, at DEBUG. |
| `agent.session.turn_ended` | The connection's live fold closed the turn on a logged frame; carries `agent.turn.id`, `agent.turn.stop_reason`, and `agent.action.id` when a local prompt opened it. |
| `agent.session.disconnect` | The session's actor wrote a `disconnected` event, and `agent.session.close_reason` says why. |
| `agent.session.mark_disconnected` | The session was marked dead by its opener because the runtime never came up. |
| `agent.pipe.reap` | A Cursor pipe was closed for idleness, with `agent.pipe.idle_ms`. |
| `agent.session.realtime.publish` | A frame reached watchers; `agent.log.event` names the status event when it is one. |
| `agent.session.rename` | Auto-naming ran; `agent.rename.outcome` says whether it named, skipped, or failed. |

Two things worth knowing when reading these:

- **An unset `agent.turn.outcome` is a signal, not missing data.** `#[instrument(err)]`
  records an error only on an `Err` return, so a turn whose future is *dropped* — a pipe torn
  down under it — closes its span with no error and looks identical to a clean finish. The
  outcome field is recorded explicitly on the way out; if it is absent, the turn did not
  return.
- **The idle-check DEBUG line fires every tick, not just the reaping one.** `agent.pipe.reaped`,
  `agent.pipe.active_turn` and `agent.pipe.idle_ms` on the ticks that did *nothing* are what
  show a deadline sitting long expired while a live turn held the pipe open. Production does
  not ship DEBUG, so the same condition is also said at WARN — `cursor pipe idle past its
  deadline but held open by a turn or an admitted command`, with the in-flight turn's id and
  age — once the pipe has been held open for half an hour, and once per half hour after.

Log lines to search for when a session's queue is not draining, in the order a stuck
prompt passes them:

| Line | Where | Means |
| --- | --- | --- |
| `forwarding an agent session command` | the replica that took the request | The command left for the managing replica; this replica reports `Sent` regardless of what happens next. |
| `executed a forwarded command` / `forwarded command failed` | the managing replica | The command arrived, and what it returned (`Completed` or `Queued`). Absent means the Redis hop lost it. |
| `action queued behind the turn in flight` | the managing replica | Why the prompt is waiting: the in-flight turn, its action id, and `in_flight_age_secs`. |
| `recovering a run started elsewhere` | the Cursor service | A mirror or a pre-prompt backfill is about to follow a cursor.com run; `cursor.run.still_running=true` means it will hold the turn gate until that run ends. `finished recovering …` closes it with `elapsed_ms`. |
| `waiting for the turn gate behind a mirror …` / `acquired the turn gate` / `stopped while waiting …` / `gave up waiting for the turn gate` | the Cursor service, inside `agent.turn` | The prompt is parked behind that mirror, and how the wait ended. |

## Streamed cache sync

One sync is one `cache.sync_session` (a UUID) on the app's
`graphql_cache.sync.pass` and `graphql_cache.sync.stream` spans, and the same
value as `sync.session` (with `sync.stream_index` and `sync.client`) on the
server's `soup.sync_stream` span, which every stream's request also reaches by
`traceparent`. Each stream is its own trace: app stream span →
`soup.sync_stream` → one `soup.sync_stream.page` per page → its
`graphql.execute` (resource `graphql.sync_stream.<operation>`) and, for a
lane-list statement, `soup.lane_list.fetch`.

- A sync that gave way to paging: `graphql_cache.sync.pass` with
  `cache.sync_outcome:fallback` and `cache.sync_fallback_reason`; the paged run
  that follows is `graphql_cache.backfill.run` with
  `cache.sync_mode:paged_fallback`. Compare flag on and off by
  `cache.sync_mode` (`streamed`, `paged`, `paged_fallback`).
- A slow or failing lane: `soup.sync_stream.page` by `sync.lane` and
  `sync.page_outcome`; time waited for a page slot is `sync.wait_ms`.
- One user's streams from the server side: `sync.viewer_id` (opaque) on
  `soup.sync_stream`.
- The stream endpoint's saturation and refusals are metrics, not spans:
  `soup_sync.streams.open`, `soup_sync.page_slots.used`,
  `soup_sync.turns.waiting`, `soup_sync.stream.refusals` by `reason`.

The full field list is in the
[architecture doc](../architecture/streamed-cache-sync.md#telemetry); alerts
and switches are in the [runbook](../runbooks/streamed-cache-sync.md). Client
spans export only for the `enable-browser-otel` cohort; the server spans and
metrics cover everyone.

## Tauri desktop memory recordings

The web frontend keeps `service.name=web-app`; distinguish native windows with
`resource.app.runtime = "tauri"` (`"browser"` for regular tabs). Tauri events carry
`service.instance.id`, a UUID for the native launch. Explicit macOS recordings add
`macro.recording.id`; this remains stable across webview reloads and is shared by
frontend traces, logs, and `app.memory.sample` spans.

Launch instructions and memory field definitions are in the
[Tauri recording guide](../../apps/web/tauri/src-tauri/README.md#desktop-memory-recording-macos).
Quit any existing instance before launching with the recording arguments.
The native title bar shows a shortened recording ID; find the full ID in the
`Desktop memory recording enabled` startup log or any recording span's resources.

TraceQL examples:

```traceql
{ resource.app.runtime = "tauri" && resource.macro.recording.id = "<recording UUID>" }
{ resource.macro.recording.id = "<recording UUID>" && name = "app.memory.sample" }
```

Each action span has its latest memory sample at start and end (`.end` suffix).
Use `macro.memory.web_content.footprint_bytes` for the frontend renderers (WebKit
WebContent or Chromium renderer processes) and
`macro.memory.frontend.footprint_bytes` for all measured helpers together.
Check `macro.memory.frontend.status` and sample age before interpreting readings.
Missing/unavailable values are not zero. The Rust host is reported separately as
`macro.memory.native.*`. Sample spans retain native timestamps after a webview
pause; sessionStorage avoids duplicate draining on ordinary reloads.

Outside recordings, macOS desktop launches put the per-role and frontend
`macro.memory.*` fields (with `macro.memory.status=current`, no sample age) on
the perf-sampled `app.runtime.sample` span, once a minute, for fleet-wide memory
by process role. A sample that takes over three seconds reports only
`macro.memory.status=timeout`, and a failed sample or a binary without the
command leaves the fields out, so filter on `status:current`.

Backend spans join through the existing `traceparent` trace ID; recording resource
attributes belong to the frontend, and are not automatically copied onto backend
services. Correlate complete traces by finding their frontend span. Always-on
client sampling does not override downstream sampling or prevent transport loss.

## Web performance traces

How to add these flows is in the `instrumentation` skill; this section is how to
find and read them.

### Finding them

Boot, navigation, view loading and in-view interactions are `perf`-class traces.
Search `{ resource.service.name = "web-app" && span.macro.sampling.class = "perf" }`,
or by root name: `app.boot`, `navigation`, `view.<route id>` (with `route.id`),
`list.open`, `channel.tab`, `form.tab`, `email.tab`, `email.attachment.open`,
`quick_access.open`, `quick_access.input`, `calendar.event.open`,
`message.send`, `email.send`, `input.typing_burst`, `app.runtime.sample`. Then
open the full trace.

- `list.open` runs from a list row's open action (Home, Mail, Soup lists,
  tasks, CRM) through any notification lookup to the opened view's paint; its
  `navigation` and view are children. `entity.type` says what opened.
- `message.send` runs from a channel composer send to the optimistic message's
  paint opportunity (`message.id`, `channel.id`); delivery stays on the separate
  `channel.send` trace with the same `message.id`.
- `email.send` runs from Send (after the composer's checks) to the sent state;
  `email.send.queued` says whether the durable outbox took it. Early refusals
  are `cancelled`, failures `error`.
- `email.tab` contains the restarted `email.list` flow and its
  `email.list.items` phase; on first load `email.list` is a phase of the mail
  view.
- `calendar.event.open` times opening an event's details (`calendar.event.origin`
  is `grid` or `agenda`).
- `email.attachment.open` runs from a click on a Mail attachment chip to the
  opened file viewer's paint (`email.attachment_id`, `email.attachment.viewer`).
  Its `email.attachment.document` phase is the request for the attachment's
  Drive copy; the email service's `email.attachment.document` span under it
  says whether the copy was made (`attachment.document_created`) and times the
  provider download and the store. The file's prefetch phases follow, then the
  `navigation` and view.

Traces belong to a sampling class (`apps/web/src/observability/sampling.ts`):
`perf` is kept for 5% of production users and every user in dev, local builds
and explicit native recordings; `always` is kept for everyone. Each class is
decided once per user per class at enablement, from a hash of the signed-in
user id (the document's `frontend_instance_id` before sign-in) salted with the
week, so the cohort rotates weekly; `Telemetry.config.sampled('perf')` reads
it. Spans started before enablement are buffered and placed at export.

A span joins its parent's trace when that trace is exported. Otherwise a phase
(`span.span`) is dropped with it, and any other span starts its own trace when
its own class is kept and is dropped when it is not; a span that asks for no
class is always kept. Unsampled users drop perf traces and install no
runtime-resource or typing listeners, while requests and other spans started
inside a dropped perf trace (`Telemetry.span`) start their own trace instead,
so backend traces are never lost to perf sampling.

### Span model

Every perf trace has one root. Phases are `<area>.<phase>` (`channel.messages`,
`doc.load.context`); nested flows for a mounted subtree end in `.view` when the
area has several (`channel.messages.view`). Names are static: no ids, counts or
content in a name. In Datadog the span name is `resource_name` (the
`operation_name` is the span kind, such as `Internal`), except HTTP client
spans, whose `resource_name` is the method and whose path is `@http.url`. The
`perf-investigation` skill has verified Datadog query shapes.

| Root | `flow.kind` | Started by | `route.id` |
| --- | --- | --- | --- |
| `app.boot` | `boot` | `observability/boot.ts` | The innermost view it opened |
| `navigation` | `navigation` | split-router commit (`runner.ts`) | The innermost view it opened; none when it opened no view |
| `view.<route id>` | `view` | `RouteView` in `split-router/solid/outlet.tsx`; a root only when no navigation is open, otherwise a phase of it | Its route |
| Other `<TraceFlow>` roots (`quick_access.results`, `doc.editor` after the view settled) | `view` | `TraceFlow` | Last opened view |
| `quick_access.open`, `quick_access.input`, `channel.tab`, `form.tab`, `email.tab`, `email.attachment.open`, `list.open`, `calendar.event.open` | `interaction` | `beginInteraction` | Last opened view, or the innermost view it opened |
| `database.cell.editor.open`, `database.cell.commit`, `form.submit`, `message.send`, `email.send`, `input.typing_burst` | `interaction` | `startUiOperation` | Last opened view |

`urql.reconcile` and `graphql_cache.ipc.request` are perf-class spans that are
not flows (no `flow.kind`); `app.runtime.sample` is a point sample.

Attributes every perf trace carries, set by the owners (`ui-operation.ts`,
`flow.tsx`, `packages/observability` tracing), not by call sites:

| On | Attributes |
| --- | --- |
| Every span in a classed trace, including HTTP client spans started in it | `macro.sampling.class` (the class it asked for, else its parent's) and `macro.sampling.rate` (that class's rate; weight by its inverse) |
| Roots | `flow.kind`, `route.id` (when known), `ui.operation`, `ui.outcome` (`success`, `cancelled`, `hidden`, `timeout`), `ui.elapsed_ms`, `ui.work_to_ready_ms` (success only), `ui.long_task_count`, `ui.long_task_overlap_ms`, `ui.long_animation_frame_count`, `ui.long_animation_frame_overlap_ms`, `ui.long_animation_frame_blocking_ms`, `ui.visibility`; with a long frame in the window, its attribution (below); with an input event, `ui.input_to_ready_ms`, `ui.input_to_paint_opportunity_ms` and `ui.event_*` |
| Flow roots | `flow.phase_count` (child spans opened), `flow.ready_phase_count` (`usePending` phases already loaded when reached) |
| Phases | `flow.root` (the root's name), `route.id` (the nearest view's), `flow.outcome` (`success` or `cancelled`) |
| A phase's parent | `<phase>.waited`: `false` when it was already loaded (cache or an earlier load), `true` when the flow waited for it |
| Resource (Datadog tags and facets) | `service.name=web-app`, `service.version` (Datadog `version`), `deployment.environment` (Datadog `env`), `app.runtime` (`browser`, `tauri`), `app.platform` (`web`, `desktop`, `ios`, `android`), `os.type` (`darwin`, `windows`, `linux`, `ios`, `android`, `chromeos`, `unknown`), `frontend_instance_id`; native apps add `macro.native.version` (the marketing version, `2.5.0` on every Android build) and `macro.native.build`, the installed binary's build number (Android versionCode, iOS CFBundleVersion, desktop release build), absent when the binary can't report it. `service.version` names the web bundle, which reaches old binaries over the air: split native builds by `macro.native.build` |

Entity context is opaque ids and categories only, on the phase that loads the
entity (`block.type` and `document.id` on `block.data`, `channel.id`,
`entity.type` and `entity.id`); never titles, text, queries or addresses.

Requests join the flow that started them. urql query bindings and TanStack
queries (`lib/queries/flow-trace.ts`) created inside a flow send their request
in that flow's context while it loads; an imperative `client.query` sends its
first request in the span it was called in (`captureTraceParentExchange`). So
`graphql.transport` and `http <method> <path>` spans are descendants of the
flow node and carry `traceparent` to the backend. They hang under the flow
(`view.*` or a nested `TraceFlow`), not under the `usePending` phase that
watches the query. A refetch after the flow settled, and global background
queries (pending sends, Command-K sources), start their own traces.

Entity writes (`entity.trash`, `entity.delete_permanently`, `entity.restore`,
`entity.duplicate`, `entity.update_share_policy`, `entity.move`,
`entity.rename`) name their span as the mutation's trace parent
(`TRACE_PARENT_CONTEXT_KEY` in the urql operation context); other mutations
join no trace. A write without an optimistic response sends `graphql.transport`
under it, then applies the response's cache effects in
`graphql.mutation.cache_effects` (`cache.effect_count`,
`cache.deleted_record_count`, `cache.effects_applied`, `cache.failure`), with a
`graphql.mutation.cache_write` or `cache_delete` child per effect and, in the
native apps, the `graphql_cache.ipc.request` spans for each host call under
those (subscription effects nest theirs the same way). The caller waits for
both phases. An IPC span exported inside such a trace keeps its own `perf`
class and rate tags, so don't weight those by `1 / macro.sampling.rate`. A queued write (`entity.move`, `entity.rename`) holds
`graphql.mutation_queue.enqueue` and, when the page that queued it sends it,
`graphql.mutation_queue.attempt`, which can end after its parent; a replay
after a reload starts its own trace, found by `mutation_queue.item_id`.

### Request and response body timing

HTTP client spans (`http <METHOD> <path>`, from `safeFetch`) end when the
response headers arrive (`http.timing_scope=until_response_headers`), timed by
`http.response_headers_ms`. `graphql.transport` ends there too, timed by
`graphql.response_headers_ms`, except that a projection request's ends after
the projection check (`graphql.response_inspection_ms`, which includes its
body) and a legacy retry's after the retry's headers. The body is timed on its
own, because on native it can take far longer than the headers: the Tauri HTTP
plugin hands it to the WebView in chunks over IPC.

| Attribute | Meaning |
| --- | --- |
| `http.body_ms`, `graphql.body_ms` | From the headers of the response the client returned (a legacy retry's, after one) until the first read of its body (`json()`, `text()`, `arrayBuffer()`, ...) settled. `safeFetch` reads JSON with `json()`, so this includes parsing; urql reads `text()` and parses afterwards. Only on `complete`, `error` and `aborted`. |
| `http.body_outcome`, `graphql.body_outcome` | `complete`; `error` (the connection broke mid-body, or invalid JSON); `aborted` (the request's signal); `unread` (released without a read: an error status or a `HEAD` request `safeFetch` did not read, a response read only through a clone or its `body` stream, such as the presence coalescer's shared original); `incomplete` (a read still running 60 seconds after the headers); `stream` (`text/event-stream`, `multipart/*`, NDJSON: never timed, and the span is not held open); `empty` (a status without a body: 204, 304, ...). |

The span keeps its end time and is exported once the body settles, at most 60
seconds after the headers; its `<attribute>.end` copies (such as
`frontend_instance_id.end`) are taken then. Only the first read is counted,
never a clone's. Chart it from the `macro.web.http.body_ms` and
`macro.web.graphql.body_ms` span-based metrics (`@http.body_outcome:complete`)
or aggregate the indexed spans; the `perf-investigation` skill has the query.

### Boot (`app.boot`)

Search `{ resource.service.name="web-app" && name="app.boot" }` after a cold
navigation or reload. `app.boot` is an interaction (`beginInteraction` with
`startTime: 0` and `closeOnJoin`) that starts at browser navigation time,
including work before JavaScript evaluated. The router's initial `navigation`
and the first view join it even when the lazy view mounts after the navigation
commits; a first view that unmounts before loading (a redirect) leaves it open
for the next. It finishes at that view's paint opportunity; otherwise `ui.outcome` is
`hidden`, `cancelled` or `timeout` (30 seconds), also copied to `boot.outcome`.

The iOS app holds boot while its page starts hidden (a background reload after
iOS killed it; `lib/tauri/hidden-start.ts`). Such a boot starts when the page
was shown, not at navigation, and carries `boot.hidden_start.wake` (`shown` or
`call-answered`) and `boot.hidden_start.wait_ms`; navigation phases and marks
from before it are left out.

When it finishes, `observability/boot.ts` reconstructs from the Performance API:

- `boot.dns`, `boot.connect`, `boot.tls`, `boot.request`, `boot.response`,
  `boot.dom` from navigation timing, plus `boot.navigation_type`.
- `macro.*` performance marks as events, and `boot.auth.refresh` intervals
  paired from `macro.auth.refresh-start/end`, including refreshes the async
  session entry completed before the provider registered. This is frontend
  timing only; that pre-provider request's backend span is not linked.
- `boot.resource.{script,wasm,font}.{count,encoded_bytes,decoded_bytes,transfer_bytes,duration_ms}`
  aggregates. No resource URLs or per-resource spans are recorded.

Long-task aggregates come from the shared UI-operation observer, like every
other root.

Rendering never waits for telemetry enablement or native diagnostics. The
provider registers immediately and buffers at most 2,048 ended spans; promise
resource attributes (diagnostic identity) still enrich spans that ended early.
Exporters and outgoing trace headers stay off until enablement resolves, and a
denied or failed decision drops the buffer. An explicit native recording keeps
every span and picks its exporter destination.

### Navigation and view phases

Router commits start a `navigation` interaction; each routed view is a
`view.<route id>` flow under it, keyed on route params, so an in-place param
change restarts the flow and its loads are timed like a fresh mount.

Phases you will see:

- Blocks: concurrent `block.component` (lazy module) and `block.data`; routed
  file details use `document.load`. Either passes its span into `doc.load` →
  `doc.load.context` and into the sync socket's `traceparent`. Image and PDF
  details time `document.load`'s phases: `file.metadata`, `file.location`
  (`file.location.attempts` counts the polls while a just-stored file is
  finalized), `file.transfer` (`file.size`) and, for PDFs, `pdf.parse`;
  `file.prefetched=true` means an earlier action (an email attachment's open)
  already loaded the file, under that action's span. `doc.editor` and
  `doc.editor.initialize` time the editor subtree and its initial sync; snapshot
  phases share the same flow. One open is one navigation/view trace; there is no
  `doc.open` root. `doc.create` ends at navigation and the new view owns the
  load; AI edits have their own `doc.edit` phase.
- Agents: `agent.session.load` (cache read/fold, session fetch, log fetch, fold
  and paint timings) when the view acquires a session; `agent.provision` waits
  for a newly created one; `agent.transcript` waits for the first visible
  transcript, cached or not. An already shared session adds no load span. The
  fold stage includes synchronous listener projection, reported separately as
  `agent.session.load.projection_ms` with its message count; do not add the two.
  A slow fold with a similarly slow projection is main-thread store work, not
  WASM.
- Lists and details: `channel.messages`, `channel.detail`, `email.thread`
  (with `email.thread.identity` inside it; see [Email thread opens](#email-thread-opens)),
  `database.detail`, `database.rows`, `calendar.target`, `calendar.occurrences`
  (per mounted page), `activity.feed`, `activity.overview`, `home.items`,
  `home.list`, `drive.items`, `reviews.items`, `settings.plan`, shared Soup
  `list.items` / `list.search.remote` / `list.search.local`, and mobile search
  `search.names` / `search.rank` / `search.full-text`.
- Entity details: a task project `EntityDetail` shows (Home's project route)
  is an `entity.detail` flow keyed on the project, with `entity.type=initiative`
  and `entity.id`, inside the host's view flow, with `project.detail` under it.
- Canvas: `canvas.context`, `canvas.location`, `canvas.download` (legacy files
  only), `canvas.parse`, `canvas.sync`.
- Presentations: `block.data` holds `pptx.load.metadata` and
  `pptx.load.fetch` (`pptx.bytes`); then `pptx.collab` (shared session
  loading), `pptx.open` (`pptx.engine.open` in the worker) and
  `pptx.first_slide` (until the stage's first `pptx.render` lands). After the
  load, `pptx.render` (`pptx.render.purpose` stage, thumbnail, show or export;
  `pptx.render.cache` miss or stale where a cache was consulted),
  `pptx.apply` (`pptx.apply.op_count`, `pptx.apply.op_kinds`,
  `pptx.apply.grouped`), `pptx.undo`/`pptx.redo`, `pptx.collab.apply` and
  `pptx.outline` are `perf` roots; `pptx.save` (with `pptx.engine.save` and
  the upload) is unclassed. The engine worker exports no spans: each answer
  carries its timing, recorded as a `pptx.worker` child and as
  `pptx.worker.queue_ms` / `pptx.worker.execute_ms` on the request span, whose
  own duration is the main thread's round trip
  (`apps/web/src/lib/core/pptx-engine/telemetry.ts`).
- CRM: `crm.company` / `crm.contact` keyed by record and section, with
  `crm.record` (metadata) and `crm.items` (enabled record lists), plus
  `crm.personal-views` / `crm.team-views`.
- Forms: `form.tab` contains one `form.build`, `form.responses` or
  `form.settings` child (Responses adds `form.responses.summary` and the grid's
  row phase); `form.layout` times layout initialization. The respondent route
  is `view.form-respond` with `form.detail` and `form.response`; `form.submit`
  runs from Submit to the next paint opportunity, with HTTP below it.
- Channel tabs: `channel.tab` contains the selected `channel.<tab>.view` phase,
  for routed and block channels alike.
- Command-K: `quick_access.open` starts at the hotkey and joins the
  `quick_access.results` flow, whose `quick_access.sources` phase waits for
  sources. `quick_access.input` starts at the input event and contains
  `quick_access.debounce` / `quick_access.sources`; a newer input cancels the
  previous results flow and moves a still-pending source phase to it. For a slow
  `quick_access.search`, compare `quick_access.search_page` with
  `quick_access.materialize` and the `search.page_count`,
  `search.materialized_count` and `search.index.count` attributes;
  `search.index.last_build_ms` is the latest index rebuild, not another phase.
  Rows a slower read decides (Mail threads shared with the viewer, or every
  cached thread on a cold start until the viewer's inboxes are read, in
  `quick_access.viewer_inboxes`) join later, in `quick_access.complete_rows`:
  `search.completion_count` is how many pages waited on such a read and
  `search.pending_count` how many rows it decides.
  `search.refresh` is false on the first answer for a query or category and
  true when a cache change replays a window already on screen, so filter on
  `search.refresh:false` with `search.query_length` above 0 for what a person
  waited on after typing.
  `search.engine_restarted` is true when the cache engine was replaced while
  the search was pending, which is a search issued in the restart window after
  returning to the tab. A failed search names its cause in
  `search.failure_kind` (the cache's rejection code such as
  `owner-handoff-blocked` or `owner-epoch-lost`, otherwise the cache error
  class such as `timeout`, the host's 10 s read timeout) and the step that
  gave up in `search.failure_phase` (`search_page` or `materialize`).
  `search.buckets` names the list: `channel,dm,chat,document,note,project,task`
  is the Soup local search pool behind the Home, Drive, Tasks, Soup view and
  universal input searches, not Command-K.
  Only query lengths and counts are recorded. `email.drafts.discover` is
  event-driven local draft discovery, coalescing same-microtask notifications.
- Preloading: block intent records `block.preload` with parallel
  `block.preload.code` and `block.preload.data`; idle warming records
  `block.preload.background`. To check the waterfall, open a document or
  conversation from its list in a fresh session, return, and reopen it: hover,
  focus and pointer press start both the data request and the lazy chunk, and
  background imports wait for the first view and stop during active requests.

### Reading phases

- A phase already settled when its flow reached it emits `<name>.ready` instead
  of a span and sets `<name>.waited=false` on its parent. That means it did not
  wait, not that the cache was hit; use the explicit cache fields on lifecycle
  spans to compare warm and cold. On the root, `flow.ready_phase_count` against
  `flow.phase_count` shows how much of a view was already warm.
- Background refetches after readiness do not extend or reopen a flow.
- Phases overlap (`block.data` and `block.component` run concurrently); never
  add durations together.
- On roots, compare `ui.work_to_ready_ms`, `ui.input_to_ready_ms` and
  `ui.input_to_paint_opportunity_ms` (when an input event was supplied) with
  `ui.long_task_*` and `ui.long_animation_frame_*`. These are a two-frame paint
  opportunity and overlapping main-thread work, not proof a pixel painted or
  that the flow caused every task.
- Long-frame attribution on roots comes from the frames overlapping the root's
  window (input event to finish), read 150 ms after the root finishes (at once
  when it is cancelled, times out or the page hides) because Chrome reports a
  frame only after presenting it; the span keeps its real end.
  Fields: `ui.long_animation_frame_max_ms`, `_max_render_ms` (rendering phase of
  the longest frame) and `_max_style_layout_ms` (its style and layout),
  `_forced_style_layout_ms` (forced layout by scripts, all frames),
  `_script_count` (scripts reported, at most three), and for the up to three
  longest scripts
  `ui.long_animation_frame_script_<1..3>.{invoker, invoker_type, source_url,
  source_function, source_char_position, duration_ms, forced_style_layout_ms}`.
  `source_url` is origin and path only; page code (inline handlers, Tauri IPC
  replies) is `<origin>/(document)`, other schemes keep only the scheme, and
  invokers drop element ids and `[src=…]`. The invoker is the entry point the
  browser called: every Solid `onClick` is `#document.onclick` in `solid-js/web`,
  and promise continuations go to whoever awaited first, so resolve
  `source_url` + `source_char_position` through the build's source map
  (`<chunk>.js.map` next to the chunk) to find the code. Chrome and Edge only
  (desktop CEF included); Safari and Firefox have no Long Animation Frames.
- `flow.outcome=success` means the UI reached readiness, which can be a
  terminal error panel; read connected HTTP spans to tell whether data loaded.
  Exclude cancelled, hidden, timeout and error outcomes from load percentiles.

### Measuring locally

- Use an isolated Playwright Chrome with CDP `Emulation.setCPUThrottlingRate`
  `rate: 4`; warm each route once, then collect at least five opens with the
  same data and viewport. Record the median, dominant phase, long tasks and
  trace ids before and after.
- Never compare a cold Vite module compilation with a warm route, or substitute
  login/error screens for unavailable authenticated surfaces.
- When a before/after table suggests a regression, alternate A/B (or ABBA/BAAB)
  for at least seven samples per version with the same account, content,
  throttle, viewport and view settings; copy local preferences when the
  frontends use different origins. Keep warm-up reloads and CPU profiling out of
  the timed samples, and report paint opportunity and the changed phase
  separately. For layout regressions, also compare CDP layout/style counts.
- Keep injected error probes separate from successful-latency samples.
- Cold-start and warm-cache methodology is in
  [navigation](navigation.md#cold-start-admission).

## Runtime CPU and memory samples

`app.runtime.sample` is a perf-class point sample per ~60 s of visible-tab time
for perf-sampled users. Hiding pauses it, returning starts a fresh window, and
late memory reads from an old window are dropped; back/forward-cache restores
restart it. Group by `app.platform`, `app.runtime`, `os.type` and app version,
and plot against `runtime.session_age_ms` (age of this document, reset on
reload):

- `macro.memory.browser.bytes` (source `user_agent_specific`): browser aggregate
  memory, only when cross-origin isolated and supported. Otherwise
  `macro.memory.js_heap.{used,total,limit}_bytes` (source `js_heap`), Chromium's
  heap estimate, not resident memory. `macro.memory.browser.source` is
  `unavailable` when neither API works.
- `runtime.long_task.ms` and `runtime.long_animation_frame.blocking_ms` over
  `runtime.window_ms`: blocking-work fractions, **not CPU utilization** (short
  tasks, raster and GPU work are missing). Long tasks and LoAF overlap; never
  add them. Unsupported totals are omitted, not zero: check
  `runtime.long_task.supported` and `runtime.long_animation_frame.supported`.
- `runtime.route_views.count`: live route component owners, including hidden
  retained panes and route ancestors, not history snapshots.

The sampler reads the shared UI-operation observer, whose recent-entry buffer
holds 200 entries shared with Event Timing, so busy windows undercount
(`runtime.blocking_work.coverage=bounded_recent_entries`); treat totals as lower
bounds. During an explicit native memory recording, samples reuse `desktop.ts`'s
current native sample, so check `macro.memory.status` (`current`, `stale`,
`pending`), `macro.memory.sample_age_ms` and `macro.memory.frontend.status`
before comparing WebKit footprints with Chromium heap estimates. Native process
memory is collected only for explicit macOS recordings.

## Typing bursts

`input.typing_burst` is one perf-class operation per field burst. It starts at
a marked field's first `beforeinput` (joining its keyboard event when matched)
and ends on field change, blur, hide, disposal, 750 ms without edits
(`typing.quiet_ms`) or the shared 30 s operation limit. Fields opt in with a
static `data-input-surface` category (`typing.surface`): the Lexical wrapper
marks document, composer and other editors, and Command-K and grid text editors
mark themselves. Read-only and unmarked fields never start bursts. No text, key
values, selectors, namespaces or labels are exported.

- `typing.input_count` counts edit events (including paste and composition),
  not key presses, so it can differ from the interaction count.
- `typing.event_{input_delay,processing,duration}_{p50,p95}_ms` summarize Event
  Timing entries that start within the burst: entries are grouped by positive
  `interactionId`, each metric takes the interaction's maximum, then
  percentiles. Pointer entries and entries without an interaction id are
  excluded (the latter counted in `typing.event_timing_unattributed_entry_count`).
  An empty set has no percentiles, never zeros.
- Check `typing.event_timing_supported`, `_threshold_ms` (16 ms: faster events
  are never reported), `_entry_count`, `_interaction_count`,
  `_dropped_timings` (any timing kind evicted from the shared 200-entry buffer,
  not lost inputs), `_coverage` (`unsupported`, `thresholded_window`,
  `buffer_truncated`) and `_delivery` (`available_at_finish`: a blur or timeout
  can finish before later entries arrive) before comparing bursts.
- The span includes the quiet boundary, so its duration is not keystroke
  latency, and these values are not INP. `ui.event_*` describes only the
  opening event. Do not join them with the retired
  `typing.paint_opportunity_*` series.

For local comparisons, capture CDP traces at 4× throttle with about 200 edits
per surface and check that the text reached the intended editor. Keep short
Command-K queries below universal-compose promotion. For large documents, type
in a disposable Markdown document on the local stack.
