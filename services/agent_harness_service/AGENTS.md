# agent_harness_service

## What it is

The single deployed agent backend: sessions, chat/completions, public workspace
MCP, routine scheduling, and SSH/HTTP previews all run in this process. The
app-wide connection gateway remains a separate realtime service. Preview DNS,
HTTPS/SSH load balancers, and the retired projection queue have
network/resource-only Pulumi stacks; they do not host extra agent processes.

## Start here

- `src/lib.rs`: composition root (`run()`) — builds Postgres repositories, the
  container manager, channel/session services, and wires
  `macro.channels`-derived triggers into `macro.agent_sessions`. All modules
  live in the library so the crate compiles once and caches; `src/main.rs` only
  starts it (allocator, `MacroEntrypoint`, `run()`). Never add a `mod` to
  `main.rs`.
- Connections: `run()` calls `connectors::composition::compose` once, from
  cognition's config (`cognition::config::Config::connectors_config`), and
  hands its `Connectors` to every consumer: chat tool loading, code mode,
  routines' required apps, the egress proxy and sandbox listing, imports,
  Granola sync, onboarding, agent app pins and the connector tools.
  `cognition/api.rs` mounts the `/connectors` routes (with the internal-only
  `DELETE /internal/connectors/user/{id}`, which authentication_service calls
  to revoke a removed agent teammate's connections), their
  `/teammates/{account}/connectors` twin for a teammate's owner
  (`cognition/teammate_owners.rs`), and the public callbacks (MCP OAuth,
  Connect consent, Pipedream webhook). `code_mode/teammate_apps.rs` serves a
  teammate's own `/teammates/me/connected-apps…` through `agent_egress`'s
  `AccountMcpExchange`. Nothing here
  reads the `macro-connect` flag or picks a source.
- `src/api.rs`: the full agent-session HTTP API (durable metadata/log reads
  plus live in-memory transport operations), composed from each domain
  crate's own router (`agent_session`, `agent_changes`, `agent_egress`,
  `agent_harness`).
- `src/model_providers/`: per-harness runtime adapters — `cursor.rs`,
  `macrod.rs`, `in_memory.rs`.
- The paid Macro Gemini 4 catalog is off by default. Its startup inputs are
  `ENABLE_GEMINI_4_MODELS` and `GOOGLE_GEMINI_FRONTIER_API_KEY`. Stage
  `agent-harness-service/dev` before considering `agent-harness-service/prd`.
  The service evaluates Carbon's December 1, 2026 UTC cutoff at startup.
  A process started before the cutoff needs a restart afterward to offer
  Carbon. Keep both models gated until persisted signature replay,
  entitlement, and effective Developer API billing are verified in that
  environment. Neon and Carbon refuse inference while `rig::streaming` TRACE
  would log requests. Every Gemini model keeps native signatures outside the
  ACP log, in the replay store the service always wires.
- Gemini 4 uses the existing per-attempt `ai_usage_observation` journal and
  session-level `ai_usage` recorder. The offline authorization fixture
  injects activated mode for its test run. The pricing
  seed is visible to the existing recorder through `ai_effective_pricing` on
  subsequent writes after the migration commits. Verify each model, owner,
  and prompt, candidate, and thought token evidence in the existing recorder
  in dev first and then in production before enabling customer access.
- `src/containers.rs`: Daytona sandbox lifecycle; local Docker opt-in.
- `src/runtime_gauges.rs`: one task recording, every minute, what the process
  holds per session as OTel gauges (`ahs.harness.workers`,
  `ahs.harness.hydrated`, `ahs.agent_session.active` (every runtime's actors),
  `ahs.inmem.store_sessions`, `ahs.inmem.live_agents`,
  `ahs.tokio.alive_tasks`); no per-session attributes.
- `src/cognition/server.rs`: both email-service compositions inject CRM rule
  discovery; selected Team reads fail closed if a host omits that capability.
- `src/trigger.rs`: turns channel/webhook triggers into sessions.
- `src/pull_request_archive.rs`: consumes `macro.github_pull_requests` (group
  `agent-harness-pull-request-archive`) and auto-archives sessions whose
  linked pull requests finished (`agent_session::domain::auto_archive`).
- `src/internal_mcp.rs`: the internal MCP server exposed to running sessions.
  Each call runs in an `internal_mcp.call_tool` span parented from the
  request's `_meta` trace context, which the in-process agent sends
  (`mcp_toolset::TraceContext::Propagate`), so `code_mode.execution` and the
  sandbox's SDK calls join the session's trace. A request whose `_meta`
  carries `macro.dev/withhold-content` runs inside
  `genai_telemetry::withhold_content`, and a refusal of its arguments says
  only what the tool's input wanted (`invalid_arguments`).
  Both handshakes
  (`initialize`, and the 2026-07-28 revision's `server/discover`, private
  to the caller) answer `caller_instructions`: the code tools described as
  the session's turn kind defines them (`TYPESCRIPT_CODE_TOOLS` or
  `DIALECT_CODE_TOOLS`).
- `src/anthropic_gateway.rs` + `src/anthropic_gateway/`: `/anthropic/v1/messages`
  and `/anthropic/v1/messages/count_tokens` on the egress listener, for runtimes
  on Macro credits (Claude Code on a Macro computer). Both values come from
  the `macro_internal` MCP server in `session/new`/`load`/`resume`:
  `ANTHROPIC_BASE_URL` is its URL with `/mcp/internal` replaced by
  `/anthropic`, and `ANTHROPIC_AUTH_TOKEN` is the session egress token from
  its `Authorization: Bearer` header (re-minted on every attach unless the
  runtime presents the token its running agent holds, as native Herdr
  sessions do; otherwise restart the runtime with the latest one). Only sessions whose bot runs on a live Macro
  computer harness (`harnesses.computer_id`) are served; anything else, a
  failed lookup included, is a 403 with nothing forwarded. The
  `enable-macro-computers` rollout is not checked: it limits selling
  computers, not using them. Requests pass through unchanged with
  `ANTHROPIC_API_KEY`; only `anthropic-version`/`anthropic-beta` are
  forwarded. Models are a const allowlist (`ALLOWED_MODELS`, each mapped to
  its `ai_pricing` id, including the image’s bundled Claude Code Opus 4.8 and Sonnet 4.6
  defaults and agent teammates’ Sonnet 5.5 calls). `messages` is admitted as `AiFeature::AgentSession`
  for the session owner, and its `usage` (SSE `message_start`/`message_delta`
  or the JSON body) goes to the process's settling recorder, which charges
  only under `ENABLE_AI_USAGE_BILLING`. A caller that hangs up mid-stream does
  not stop the read: the rest is drained (up to ten minutes) so its usage is
  still recorded. Span: `anthropic_gateway.messages`, a child of the caller's
  `traceparent` when it sends one (an agent teammate's wake does); the header
  is never forwarded upstream.
  `/brain/anthropic/*` serves agent teammates' brains the same way, but
  authenticates the agent's own Macro API key (`anthropic_gateway/brain.rs`)
  and admits and bills its calls as its creator's regular AI usage
  (`BrainCaller::payer`: `team_agents.created_by`, or the team owner when the
  creator's account is gone), kept per agent in `ai_usage.agent_user_id`
  (`UsageContext::with_agent_user`), with no session entity. The speech and
  Fireworks gateways and `crates/brain_gateway` bill the same way. It
  serves only agents with `enable-agent-teammates` on for their creator
  (`BrainRollout` over `agent_credentials::rollout`; PostHog never targets an
  agent's own account; a deleted creator falls back to the team owner; no
  provider, no one to follow or a failed load refuses with
  403). Agent git and agent MCP keys share the same check.
  A take-over pauses only the agent's computer use (see `guest_files.rs`
  below): `/brain/anthropic` and speech keep answering, so replies and calls
  go on. While a person drives, `HeldBrains` (around the authenticator of the
  routes that drive the computer: `/brain/captcha/*` and
  `/brain/fireworks/*`) holds each of those requests until the hand-back,
  woken by `computer_screen`'s lease notifications, for at most 5 minutes (at
  once on shutdown), then answers 503 `overloaded_error` with
  `Retry-After: 10`. Take-over and hand-back notices (the driver by name,
  never their id) go only to the agent's main loop: a
  `/brain/anthropic/v1/messages` request marked `x-macro-agent-loop: main`
  (the starter agent's `behavior/agent/claude.ts` sets it through
  `ANTHROPIC_CUSTOM_HEADERS`) that offers tools, so neither the runtime's
  side queries nor Claude Code's tool-less side calls take them. They go
  last in its last user message, after its `tool_result` blocks, as
  `<macro-runtime-notice>{json}</macro-runtime-notice>` text blocks with `<`,
  `>` and `&` escaped (`anthropic_gateway/screen_notices.rs`); each is
  claimed by one request at a time, deleted once a finished answer was
  handed whole to the caller's connection (a 2xx JSON body, or a stream that
  reached `message_stop` with no broken chunk; the body's last part waits
  for the deletion) and given back otherwise: an SSE `error` after the 200,
  a broken stream, or a caller that hung up first (the rest is still
  drained, for metering only). Handed to the connection is not read by the
  agent: a hang-up after that (behind a buffering proxy, say) loses the
  notice. A caller that read the answer but closed before its end was seen
  gets it again, so delivery is at least once; each frame carries the
  notice's `id`, the same on every delivery. A subagent's requests carry the same mark and may
  take them, and they are not kept in the agent's history: a hint for its
  next turn, not a record. An agent on its owner's own Claude plan never
  reaches this gateway, so it gets no notices.
- `src/tool_permissions.rs`: the adapters `crates/agent_permissions` needs
  (who may edit an agent from `BotService::manageable_agent`, a session's
  agent and owner from the session repo, an agent's owner and identity,
  deleted or not, from the bots repository, team roles and names from the
  teams repository); its routes
  (`/agent-tool-permissions/catalog`, `/agent-tool-permissions/sources`,
  `/agent-tool-permissions/policies/{id}`, `/agent-tool-permissions/teams/{id}`,
  `/agents/{id}/tool-permissions[/tighten|/source|/detach]`,
  `/agent-sessions/{id}/tool-permissions`) answer 404 unless the caller has
  `enable-agent-permissions` (`code_mode::PermissionsFlag`; off without
  PostHog).
  The same service gates checked `ExecuteCode` programs
  (`src/code_mode/permissions.rs`, `PermissionGate`, wired into
  `RunCredentials` where the build can analyze JavaScript tools programs:
  `JsToolsAnalyzer`, on every Deno build; one that can't start is logged
  and left out, so startup goes on without JS tools; `Analyzers`). For an
  owner with `enable-agent-permissions` (`LanguageRollout`) it analyzes the program, refuses it on any `never`
  operation or when it can't be analyzed, holds it for the run's account on
  any `ask` (`macro-sdk` approval), then runs it limited to every analyzed
  call (`allowed_operations`). Flags off, a language without an analyzer, or
  plain JavaScript: nothing changes. `ShowPermissions` is offered by the
  internal MCP only then. A turn of such an owner is a dialect turn
  (`CodeModeKind`, resolved once per turn): its `ExecuteCode` runs only JS
  tools programs, with an optional TypeScript module that has no network,
  SDK or token, and refuses TypeScript; `lib.rs` wires
  `CodeModeService::with_js_tools` beside the `JsToolsAnalyzer`, with
  `code_mode::JsToolsRollout` (`enable-agent-permissions` alone; there is no
  separate JS tools flag), and hands the same service to the in-process
  agent (`with_code_mode_kinds`). Both approval holds (the owner gate's and
  the permission hold) carry the module beside the source.
  `RunCredentials` fails closed: a JS tools program the gate returned
  nothing for (its flag read off at issue time) is refused unrun. Every
  surface behind the flag, with its flag-off test, is listed in
  `crates/agent_permissions/AGENTS.md` (Rollout: one flag).
- `src/speech_gateway.rs` + `src/speech_gateway/`: `/brain/inference/stt` and
  `/brain/inference/tts` WebSockets on the egress listener, for agent
  teammates' calls (`MACRO_SPEECH_URL` in the enrollment). Same brain key,
  `enable-agent-teammates` check and admission as `/brain/anthropic`; the upgrade query must be exactly
  `model=deepgram/nova-3` (STT) or `model=deepgram/aura-2` (TTS). The gateway
  opens LiveKit Inference with a 60-second `inference.perform` JWT signed with
  `LIVEKIT_API_KEY`/`LIVEKIT_API_SECRET` (both empty: speech is off; one
  alone fails startup) and relays events. `protocol.rs` pins the session:
  Nova-3 English STT on mono PCM16 16 kHz, Aura-2 TTS as PCM16 24 kHz with a
  catalog voice; a second `session.create`, an unknown field or a changed
  voice closes the socket. Forwarded PCM seconds and synthesized characters
  are recorded once, when the socket closes, as the agent's creator's usage
  (`livekit-inference-deepgram-*` pricing rows). Upstream error details stay
  in logs. Span: `speech_gateway.session`; never record transcripts or text.
- `src/proxy_gateway.rs`: `POST /brain/proxy/usage` on the egress listener,
  the telemetry of the bytes an agent teammate's browser moves through its
  proxy pool. The computer's forwarder reports `{sessionId, totalBytes}` (a
  running total per forwarder run, both directions) every minute with the
  brain key (same `BrainAccess` auth as the other `/brain` routes). The
  route records span attributes (`proxy.session_id`, `proxy.reported_bytes`,
  agent and team) and adds the growth since the session's last report to the
  `ahs.proxy.bytes` counter. Never priced, billed or written to `ai_usage`:
  the pool is flat-rate (static IPs, unmetered). The last total per session
  is kept in memory, so a restart or another replica can count a session's
  bytes again; the exact figure is the largest `proxy.reported_bytes` per
  session on the spans. Span: `proxy_gateway.usage`.
- `src/solver_runs.rs` + `src/solver_runs/pg.rs`: the budget of an agent
  teammate's CAPTCHA run, in Postgres (`agent_captcha_runs`,
  `agent_captcha_solves`) so it holds across replicas and deploys. A run
  (`POST /brain/captcha/runs`, ended early by `POST /brain/captcha/runs/{id}/end` or when its last solve finishes; expiry is the backstop) lives 6 minutes and allows 16 Fireworks calls,
  2 of them in flight, and 2 solves; an agent has at most 1 unexpired run and
  starts at most 20 an hour and 100 a day (`budgetExceeded`), so the per-run
  call cap is also the calls-per-hour bound (20 × 16), and 6 image
  recognitions (`RunLimits::recognitions`, counted in `recognitions_used`), and the in-flight cap
  on the run row is a per-agent cap. Every model call and solve sends the run
  as `x-macro-solver-run`: missing, unknown or another agent's run is a 403
  `solver_run_required`, expired 403 `solver_run_expired`, ended early 403 `solver_run_ended`, used up 429
  `solver_run_exhausted`, two calls running 429 `solver_run_busy`. A call is
  taken by one conditional `UPDATE`; starting a run and claiming a solve
  hold a per-agent advisory lock. The end's body `{"observed": {"outcome",
  "evidence"?}}` (`ObservedOutcome`: what the agent saw the page do; `{}` or
  no body from older agents) is kept in `observed_outcome` /
  `observed_evidence`, the first one sent, even on a run its last solve
  ended; a kind it can't read (newer agent, malformed body) still ends the
  run, kept as `unknown` with the sent kind (letters, digits, `_`, at most
  64) as its evidence; another agent's run changes nothing. `track` delivers `ai_usage` tracking
  observations (begin + finalize, three tries) under the run id.
- `src/teammates.rs` + `src/teammates/`: agent teammates' wakes
  (`crates/teammate_billing`) and their work log (`crates/teammate_work_log`).
  The Anthropic gateway stamps each `/brain/anthropic` message on the wake its
  `x-macro-agent-session-id` names (`wakes.rs` `named_wake`, at its start and
  its answer's end, the end on `brain_tasks`), and the OpenAI and Gemini
  gateways stamp every call the same way (`brain_gateways.rs` `LedgerWakes`);
  a call naming none is on no wake, and a header naming no wake is a 400. The runtime calls `POST
  /brain/teammate/wakes/{id}/finish` and `/brain/teammate/work-log` with its
  key (`work_log.rs`; a row's `detail` must be its kind's), and polls `GET
  /brain/teammate/work-log/revert-requests` (pages, `nextCursor`). People on
  the team read `GET /teammates/{agent}/work-log` and ask for a self
  change's revert with `POST /teammates/{agent}/work-log/{log_id}/revert`
  (202; a teammate asking is a 403). Teams and roles come from
  their owners (`teams.rs`: `team_agents`, entity access), never raw SQL
  here. One worker on `computer_tasks` (`take_overs.rs`), every minute, logs
  take-overs of agents' computers from the screen audit.
  Credit pauses (`credits.rs`): when admission refuses a teammate's payer
  (its creator) for credits, every brain route (`BrainAccess`, and the
  Anthropic gateway's message admission) answers 403 coded
  `out_of_ai_credits` (message's leading token and `x-macro-refusal`
  header) and opens the teammate's pause; a sweep on `computer_tasks`, every
  minute on each replica that runs the computer operator (none without it),
  asks who pays now (`PgAgentCreators::seat_of`), reads each payer's
  standing once (`ai_billing::composition::pg_standing_reader`) and, once
  they can spend again, closes the pause and wakes the computer through
  `agent_waker` (`WakeCause::UsageRestored`), retrying a failed wake with
  backoff. The runtime reads them from `POST
  /brain/teammate/usage-restored` `{"after": <id>|null}` →
  `{"events":[{id, restoredAt, reason, remaining: {minor, currency}|null}]}`.
- `src/captcha_gateway.rs` + `src/captcha_gateway/`: `POST /brain/captcha/runs`
  and `POST /brain/captcha/solve` on the egress listener, for agent
  teammates' `captcha` MCP. Same brain key, `enable-agent-teammates` check and
  admission as the speech gateway (`brain::BrainAccess`). `/runs` answers
  `started` (`runId`, `expiresAt`, `modelCalls`, `solves`) or
  `budgetExceeded`. `solves.rs` owns the
  `CaptchaSolver` port, the challenge (`recaptchaV2`/`recaptchaV3`/`turnstile`;
  the page URL loses its query, fragment and credentials; non-http(s) is a
  400), idempotency through the solves ledger (a finished `solveId` replays
  its answer, one in flight is a 409 `solve_in_progress`, another agent's a
  409 `solve_id_taken`; refusals are not recorded; an unfinished solve older
  than 3 minutes died with its process and replays `vendorError`), the
  per-agent caps counted from the solve rows (1 concurrent, 20 an hour, 100 a
  day: `budgetExceeded`) and polling (every 1 s, 120 s in all, so at most
  119 polls, under CapSolver's 120 results per task; only a rate limit or an
  unreachable CapSolver (`SolverError::Unreachable`) is waited out: any other
  error CapSolver answers, an unknown code included, ends the task at once). The solve runs on its own task, so a caller
  that hangs up neither cancels it nor skips its usage. `capsolver.rs`
  is the only adapter (`CapsolverApiUrl`, `OVERRIDE_CAPSOLVER_API_URL` for
  `crates/capsolver_emulator`); a `keyBlocked` answer stops tasks from this
  process for five minutes. An Enterprise reCAPTCHA (v2 or v3) goes through the
  agent's own residential exit when its browser leases a proxy from the pool
  (`BrowserProxyService::exit_of`, read-only, behind the `AgentExits` port,
  `agent_exits.rs`): the `ReCaptchaV[23]EnterpriseTask` type with CapSolver's
  `proxy*` fields from that lease's sign-in and the `userAgent` the teammate
  sends. When CapSolver refuses that task or can't solve it (`unsolvable`, or
  `unavailable`, `invalidTask`, `unsupported`), it is sent once more
  proxyless within the same 120 s (`captcha.proxy=proxyless_after_exit`). An
  agent browsing directly solves proxyless, and the span says
  `captcha.proxy=none`, `captcha.score_risk=proxyless`. The pool's
  credentials are never answered, logged or recorded; an unreadable pool is
  a 503. `CAPSOLVER_API_KEY` and `FIREWORK_API_KEY` are
  required and non-blank (`Config::validate_captcha_keys`, run at startup and
  by `doppler_config`): solving is never off, and there is no
  `notConfigured` answer. The no-Doppler local stack runs
  `capsolver_emulator` in CapSolver's place. Only `solved` costs anything: a
  tracking observation with CapSolver's `taskId` as `provider_request_id` and
  `UnsupportedDimensions` usage, which never bills, and, only with
  `SolveLimits::charge_users` on, one `ProviderCredits` at `capsolver-<task>`
  pricing, billed to the agent's creator and kept per agent, on the legacy
  `UsageRecorder` (which settles it).
  It is off: CapSolver's terms forbid reselling without written approval, so
  Macro absorbs the cost until then. Span `captcha_gateway.solve` (`captcha.kind_requested`; once a task is
  sent, `captcha.kind` and `captcha.proxy` of the last task sent,
  `captcha.score_risk`, `captcha.polls` and `captcha.task_id`, each recorded
  once) / `captcha_gateway.start_run` / `captcha_gateway.end_run` (with
  `captcha.observed_outcome` and `captcha.observed_evidence`), with a child
  span per vendor call, `capsolver.create_task` / `capsolver.get_task_result`
  (`captcha.task_id`, `capsolver.status`, `capsolver.error_id`,
  `capsolver.error_code`: the code as sent when it is `ERROR_` and up to 48
  capitals or underscores, else `other`; `http.response.status_code`); never record the
  token, key, site key, page path or query, or vendor error text. No
  traceparent goes to CapSolver.
  `POST /brain/captcha/recognize` (`recognitions.rs`) serves the agent's
  fallback solver, which clicks or drags on the page itself: one image read
  per `recognizeId` (`recaptchaTiles` → `ReCaptchaV2Classification`,
  `vision` → `VisionEngine`, `imageToText` → `ImageToTextTask`), same auth,
  run header and refusals as `/solve`, bodies up to 2 MiB (base64 images; `/solve`
  stays at 64 KiB). Answers `recognized` (`taskId`, `answer`), `unrecognized`,
  `vendorError` or `budgetExceeded` (1 running per agent). It takes one of
  the run's 6 recognitions and never ends the run (but a run its last solve
  ended refuses it: `solver_run_ended`). Rows in
  `agent_captcha_recognitions`; a repeated id on the same run replays the
  whole answer, one running is a 409 `recognize_in_progress`, another
  agent's or run's a 409 `recognize_id_taken`. CapSolver usually answers from `createTask`; else
  it is polled, 30 s in all. Every answered task is billed like a solve, even one the gateway can't use
  (`capsolver-recaptcha-classification` / `-vision-engine` /
  `-image-to-text`). Span `captcha_gateway.recognize` (`captcha.kind`,
  `captcha.image_bytes`, never the image or question).
- `src/brain_status.rs` + `src/brain_status/`: `POST /brain/status` on the
  egress listener, an agent teammate's live status line
  (`team_agents::domain::activity`). The brain key through its own
  `PgBrainAuthenticator`, never the shared `HeldBrains`: a report goes
  through while a person drives. `enable-agent-teammates` for the creator
  is checked (`BrainRollout`, 403); admission is not, since a report spends
  nothing. `{line: string | null, kind: working | idle}` (a trimmed line of
  1-80 characters without control characters, else 400; `null` writes
  nothing) answers `{watched, screen, dm}`. An unchanged report within 3 s
  of one that looked reuses its answer, and an agent's 1:1 DMs are read at
  most once a minute. `audience.rs` reads `screen` from the agent's
  computer's fresh sockets or drive (`computers_in_use`), and `dm` from the
  connection gateway's trackers of its 1:1 DMs (channels' `OneToOneDms`,
  at most 64, the agent left out), and pushes a changed line to all of them
  in one `batch_send_unique` as `team_agent_activity`. Span
  `brain_status.report`: ids, counts and outcomes, never the line.
- `src/teammate_tasks.rs` + `src/teammate_tasks/`: keeps agent teammates'
  Tasks panes live. A Kafka consumer (group `agent-teammate-tasks`, from the
  latest offset) of `macro.properties` (a task's property set, changed or
  removed; creating a task sets its Assignees and Status, so creation counts)
  and `macro.documents` (any rename, a task's soft delete) turns each into a
  `team_agents` `TaskChange`; `pg.rs` reads the task's Assignees row and
  the change's named users against `team_agents` in one query, and
  `TasksChangedPushes` sends `team_agent_tasks_changed` to the agent's DM
  viewers through the same `HarnessActivityAudience` as the status line,
  coalesced per agent to one push a second. A failed lookup or push is
  logged and the offset committed. Spans `team_agent.tasks_changed` (counts)
  and `team_agent.tasks_changed.push`.
- `src/fireworks_gateway.rs` + `src/fireworks_gateway/`:
  `POST /brain/fireworks/v1/chat/completions` (any other path is a 404), the
  OpenAI-compatible passthrough the CAPTCHA run's Kimi K3 calls, on
  `FIREWORK_API_KEY` (Doppler `shared_ai`, required). Same brain check; each call takes
  one model call from its solver run (refusals in the OpenAI shape with
  `error.code`); only `accounts/fireworks/models/kimi-k3`, output cap at most
  2048 (also when unset or null), reasoning always off
  (`reasoning_effort: none`, whatever the caller sends: with reasoning on,
  Fireworks took 7-38 s to the first byte against ~1 s), and a stream gets
  `stream_options.include_usage`.
  Usage (cached prompt tokens as `cache_read`) is billed to the agent's creator at
  `kimi-k3` pricing on the legacy recorder, draining a stream whose caller
  hung up (the shared `anthropic_gateway::pump`), and observed in the
  tracking journal under the run with Fireworks' response id as
  `provider_request_id` (the journal never bills, so each call bills once).
  No local double: `model_emulator` speaks only Gemini. Span
  `brain_fireworks.chat` (`gen_ai.response.id` is Fireworks' id,
  `brain_fireworks.reasoning_effort` the effort sent). No
  traceparent goes to Fireworks.
- `src/brain_gateways.rs`: hosts `crates/brain_gateway`'s
  `/brain/openai/v1/responses` (OpenAI Responses on `OPENAI_API_KEY`,
  required) and `/brain/google/v1beta/models/{model}:generateContent` /
  `:streamGenerateContent` (Gemini 4 Hydrogen on
  `GOOGLE_GENERATIVE_AI_API_KEY`, required; Gemini 4 Neon only where
  `gemini_4_api_key` is set) for agent teammates' brains. Agents go through the same
  key, `enable-agent-teammates` and admission check as `/brain/anthropic`
  (not held while a person drives: only its computer use pauses), and a request marked `x-macro-agent-loop: main`
  that offers tools takes the agent's screen notices (framed by
  `anthropic_gateway/screen_notices.rs`) as one more user message. Policy,
  metering and the error shapes live in the crate (its `AGENTS.md`).
  Spans `brain.openai.responses`, `brain.google.generate_content`.
- `src/brain_bench.rs` (feature `brain-bench`, bin `brain_bench`): a dev
  server with just those brain routes, built by their real router
  constructors: one bearer key `BRAIN_BENCH_KEY` mapped to `--agent` (a
  `"User"` id, default a fixed fake agent), rollout and admission always on,
  solver runs in the migrated MacroDB at `--database-url` (required), usage
  printed as JSON lines and served at `GET /_bench/usage`. `FIREWORK_API_KEY`
  and `CAPSOLVER_API_KEY` required (`OVERRIDE_CAPSOLVER_API_URL` for the
  emulator); `OPENAI_API_KEY` optional, mounting `/brain/openai`, and
  `GOOGLE_GENERATIVE_AI_API_KEY` (plus `GOOGLE_GEMINI_FRONTIER_API_KEY` for
  Neon) optional, mounting `/brain/google` (no screen notices); `--listen`
  defaults to loopback `127.0.0.1:8490`, since it
  holds real keys behind one bench key. Never deployed.
  `capsolver_live_contract` (ignored) solves the Turnstile and reCAPTCHA v2
  test keys once each through the real adapter, and fails when
  `CAPSOLVER_API_KEY` is unset or blank.
- `src/voice_gateway.rs`: `GET /voices` and `GET /voices/{model}/sample` for
  team admins behind `enable-agent-teammates`, and for an agent teammate
  choosing its own voice under its creator's rollout (`PgAgentCreators`);
  plain members are refused (`team_agents::domain::voice`).
  The Deepgram catalog (Aura-2 only) is cached for a day, and each voice's
  fixed-line WAV sample per process, billed to the admin's team when it is
  synthesized.
- `src/browser_proxies.rs`: the residential
  proxy pool agent teammates' browsers lease from
  (`team_agents::domain::browser_proxies`, see `crates/team_agents`).
  `/team_agents` serves `team_agents::inbound::browser_network_router`: the
  computer's `GET /team_agents/me/browser_network`, `POST .../renew` and
  `POST .../failed` with the computer's browser network key
  (`x-macro-browser-network-key`, never the agent's own; the computer calls
  them under `OVERRIDE_AGENT_HARNESS_SERVICE_URL`, so
  `/agent-harness/team_agents/...` through the gateway), and
  `GET /team_agents/{agent_user_id}/browser_network/events` for the team's
  owner and admins. Each proxy's sign-in is KMS ciphertext under
  `AGENT_BROWSER_PROXY_KMS_KEY_ID` (required; the key lives in
  `infra/stacks/authentication-service`, whose key policy allows only the
  `agent-browser-proxy` encryption context). Computers are read through a
  `ComputerService` that sells none (`NoComputerSales`): the pool only asks
  which computer is an agent's and whether it sleeps. Every replica runs the
  pool's `round` every 60 s on its own `TaskTracker`, drained for up to 60 s
  at shutdown: lapse expired proxies, end unrenewed leases, check the
  proxies it claims through Macro's gateway, serve the waiting line, gauge
  the pool; each step runs even when an earlier one failed (logged with its
  step), and the pool's lock keeps replicas' changes one at a time.
  Operators import proxies, read pool counts, and serve the waiting line
  with `teammates_admin proxies`, which calls this service's internal
  routes (`POST /internal/browser-proxies/import`, `GET .../status`,
  `POST .../drain`, internal key only,
  `team_agents::inbound::browser_proxies_router`), so sign-ins are
  encrypted with this service's KMS grant; answers are counts only and the
  list is never logged. See `tooling/teammates_admin/AGENTS.md` for the
  commands.
- The operator's goldens pass (every 60 s, every environment,
  `computer.goldens.ensure`) builds, on every admitting Firecracker host, the
  goldens of `COMPUTERS_IMAGE` and `COMPUTERS_AGENT_IMAGE` it lacks
  (`hosted_runtimes` `operator::goldens`), so creates rarely wait on one; a
  failed golden is logged, not rebuilt.
- `src/computers/moves.rs`: `POST /internal/computers/{id}/move` `{"toHost"}`
  and `GET /internal/computers/{id}/moves` (internal API key only): start and
  watch moving a computer to another host; the operator's move pass (every
  5 s) does the work.
  `POST /internal/computers/{id}/retry` (same file, same key) retries a
  computer that gave up as the operator (`Event::OperatorRetry`).
- `src/computers/agent_redelivery.rs`: `POST /internal/computers/{id}/agent/redeliver`
  and `POST /internal/agents/{user_id}/redeliver` (internal API key only,
  `teammates_admin computers redeliver`): hand a running agent teammate its
  environment again (`hosted_runtimes::domain::agent_redelivery`, run by
  the operator). The operator takes a per-computer Redis lock
  (`agent-harness.agent-redelivery.lock.<computer>`, 180 s, so two
  redeliveries never land out of order), broadcasts a `RedeliverAgent` (its
  own bus event, which older replicas drop rather than run as a first-start
  hand-off) and waits (`BLPOP`, 75 s) for the replica holding macrod's socket, which issues through the auth service's
  `/internal/team_agent_enrollment/{computer}/{generation}/redeliver`
  (the agent's current key stays until it reports online with the new one),
  replaces what `IssuedAgents` kept, sends it and answers on
  `agent-harness.agent-redelivery.<id>`. 409 when the computer can't take
  it now (not running, macrod away, held, first start not over, another
  redelivery under way).
- The operator's image upgrade pass (every 10 s, development only:
  `image_upgrades_allowed` in `src/computers.rs`) advances the one unfinished
  image upgrade (`hosted_runtimes::domain::image_upgrade`), which the
  Firecracker image rollout workflow records with the `image-upgrade` binary.
- The runtime update pass (every 10 s) and the release rollout pass (every
  30 s, `computers::release_rollout`) run in every environment; release
  channel rows decide what rolls, and with none nothing does. The rollout
  pass reads release records from, and presigns bundle downloads in, the
  required `TEAMMATE_RUNTIME_BUCKET` in the process's AWS region. The
  agent-harness-service Pulumi stack owns the value (`macro-nix-cache`) and
  writes it into Doppler dev/prd; `local/lcl_personal` sets it by hand; the task role may list that bucket and read
  only `agent-runtime-bundles/*` in it. Its origin is
  `TeammateRuntimeBucketUrl`, which enrollments carry to computers and the
  update pass checks bundles against: keep the two naming one bucket. The
  rollout pass runs on the hosts the operator drives (`driven_hosts`).
  See hosted_runtimes' `domain::release_rollout`.
- `src/runtime_operations.rs`: the operator's teammate runtime routes,
  internal key only (`hosted_runtimes::inbound::operator_router`):
  `/internal/release-channels*` (list, create, settings, candidate,
  target, promote, pause, resume, pin; `ChannelAdmin` over MacroDB and the
  release catalog in `TEAMMATE_RUNTIME_BUCKET`) and, where a fleet is
  attached, `/internal/runtime-updates*` (request one computer's update,
  read its outcome). `teammates_admin channels` and `runtime` call them,
  as does the Agent runtime rollout workflow; answers carry ids, versions,
  settings and counts, never the bundle's presigned URL.
- `src/computers/agent_enrollment.rs`: the operator's `AgentEnrollmentSource`;
  every computer creation asks the auth service's internal
  `/internal/team_agent_enrollment` route, so an agent computer never enrolls
  without its agent; a redelivery asks its `/redeliver` sibling.
- `src/computers.rs`: passes shared computer/pairing IDs and validated Macro buyer IDs
  directly between the hosted-runtime and harness services; configures the optional fleet operator, runs fleet effects,
  timers and reconciliation, and reports macrod presence. `COMPUTERS_FLEET` selects
  `firecracker` (every `hosted_runtime_host` row with an endpoint, through
  `HostFleets`) or local-only `docker`; absence means no attached fleet, emits one
  startup warning and starts no operator. `incus` is retired: it logs an error and
  attaches no fleet (removed once Doppler dev/prd no longer set it). Selected groups
  remain strictly validated.
  Shutdown stops computer passes through the shared CancellationToken and waits
  on their TaskTracker; fleet effects drain for up to thirty seconds and release
  unfinished leases. See hosted_runtimes' AGENTS.md for redeploy grace,
  bounded effect execution, and hard-kill recovery.
  `COMPUTERS_IMAGE` names the versioned image new computers are created
  from: a Firecracker image such as `macro-box/2026-11-10`, or a Docker tag;
  `COMPUTERS_AGENT_IMAGE` the agent-mode one agent teammates' computers get
  (`macro-box-agent/2026-11-10`, `macro-box-agent:latest`). Each
  computer records its own image; existing computers move only through an
  image upgrade (the pass above), never by changing this value.
  HostedHarnesses pairing records the buyer as the harness owner, but the
  harness belongs to the computer's team: its owner and admins manage it
  (Claude sign-in included) and every member can run agents on it.
  `src/computers/default_agent.rs` creates the team's `<buyer first name>'s Agent`
  (`Agent` without one, read from `macro_user_info`) coding agent through
  `BotService::create_agent` as the buyer (macrod harness, `default` model, all
  channels, owner connections, the bots default of bypassing permissions on a
  computer), skipping a harness `HarnessAssignments::bots_on_harness` already
  lists; the handle is the settings editor's slug, suffixed past handles the
  buyer sees. `HostedHarnesses::revoke` revokes the harness, then deletes every
  agent bound to any harness the computer had (`HarnessAgentDeletion`); computer
  harnesses keep their agents bound when deleted, so a retry still finds them.
- Computer lifecycle and gateway adapters carry canonical `ComputerId` and
  `HarnessId`; unwrap only at the harness/storage boundary.
- `src/computers/claude.rs`: Claude sign-in on Macro computers. All routes
  require the caller's `enable-macro-computers` flag through
  `hosted_runtimes::domain::rollout::ComputerRollout` (missing providers/flags
  and evaluation errors return 403 with `code: rollout_disabled`; a caller
  without manage rights gets a 403 with no code) and an attached fleet (503).
  `POST /harnesses/{id}/claude-sign-in` → `{url}`,
  `POST /harnesses/{id}/claude-sign-in/complete` `{code}` → `{signedIn}`
  (a failed sign-in carries a `code` saying how to recover:
  `invalid_code` 422 and `sign_in_expired` 410 need a new sign-in,
  `malformed_code` 400 a fresh paste, `computer_unreachable` 503 and
  `computer_busy` 409 a retry; harnessd's own CLI timeout ends the sign-in
  and answers `sign_in_expired`, while this service timing out on harnessd
  is a bare 504 that lets the code be sent again),
  `POST /harnesses/{id}/claude-sign-out` → `{mode}`, and
  `GET /harnesses/{id}/claude-mode` → `{mode, account?}` (all manage rights).
  The sign-in link must be `https://claude.com` or `claude.ai` at exactly
  `/cai/oauth/authorize` or `/oauth/authorize`. A reported login needs a
  credential id of at most 100 `[A-Za-z0-9:._-]` bytes and an expiry no more
  than 400 days out (past expiries are real and allowed).
  The account has a signer, sign-in time and expiry, never an email or plan:
  Claude's setup-token credential names no account. Each route runs in a
  tracked task, so a completion whose caller left still records its signer.
- `src/computers/harnessd.rs`: `Harnessd` runs one `harnessd_protocol`
  request per `Fleet::exec(computer, ["harnessd"])` (request on stdin, one
  answer line on stdout) and writes the computer's Claude login rows from
  harnessd's status, under a per-computer Postgres advisory lock held from the
  command through the status read to the write. The lock is a session
  advisory lock, like the agent-session lock, taken with
  `pg_try_advisory_lock` on a dedicated pool of 4 connections (5 s acquire
  timeout): a computer another request holds answers 409 Busy at once, and
  the status pass skips it. The
  `ClaudeStatus` pass (every 60 s) refreshes every awake computer under the
  same lock (a sign-in nobody finished ends there once it is ten minutes old), and `sign_in_ahead.rs` refreshes on connect and then starts a
  sign-in when setup is unfinished or the credential expired, never on an
  agent teammate's computer (which runs on Macro's model access; `claude.rs`
  refuses it too). Spans:
  `computer.harnessd.command`/`.refresh`/`.refresh_all`.
- `src/computers/screen.rs` + `src/computers/screen/`: agent screens over
  VNC (domain in `crates/computer_screen`). `POST
  /computers/{harness_id}/screen/tickets` `{transport: vnc, surface: desktop,
  mode}` → `{ticket, expiresAt, url}` takes the account holder's own
  credential (`AccountHolderOrInternal`), refuses programs
  (`is_program_run`) and agent accounts, checks the rollout and the harness
  (`View` to watch, `Manage` to drive; `access.rs` adapts both, and people's
  names, to the domain's ports), limits tickets per person, and mints a
  single-use 60 s ticket.
  The existing `computer.screen.session` span records relay progress and a
  bounded close reason. It joins the ticket trace and carries the browser's
  journey and attempt number where supplied. The `computer.screen.tunnel`
  child distinguishes relay and input and records the guest image when
  resolved. The session records the local macrod connection epoch separately
  when the runtime is registered on this replica.
  `GET /computers/{harness_id}/screen/ws?ticket=` redeems it and runs the
  socket (`socket.rs`): binary frames are raw RFB both ways, text frames JSON
  control (`takeOver`, `handBack`, `input`, `visibility`, `stop`; server
  `state`/`error`/`ended`), with access (rollout included) re-checked and the
  socket marked seen every 30 s and on every take-over (three failed lookups
  in a row end it, as do three failed touches or a row another socket ended
  as `lost`); a driver who loses access releases the lease at once.
  `handBack` may name its `leaseId`: a tab that missed a newer drive of the
  same person's gets `staleHandBack` and a fresh `state`, and nothing is
  handed back (an idle socket's hand-back names its own drive too).
  `state.activity` is the agent's status line (`{line, kind, at}` or null),
  sent again whenever `team_agent_activity_changed` says it changed; a
  lagging socket, or one told to resync after the listener reconnected,
  reads it again (keeping the shown line if that read fails), and a change
  older than the shown line is ignored. Each re-send runs in span
  `team_agent_activity.show`, under the relay of the report that changed
  the line.
  `state.driver` is `{name, isYou}`, never a user id; `state.leaseId` is an
  opaque id per drive. A socket with no `visibility` `visible: true` (the
  viewer repeats it) and no input for 10 minutes, or 2 minutes after
  `visible: false`, ends `idle`, handing back if it drives. A person opens at most 4 sockets on a
  computer, and a computer 16 watching sockets (`tooManySockets`; driving
  sockets don't count against it). Its own task writes the WebSocket
  through a bounded outbox, so a viewer that stops reading never stalls the
  loop: media waits when the outbox fills and resumes as soon as a frame
  leaves it, and a write that takes 10 s ends the socket. Raw RFB from the
  viewer that media has no room for waits in the loop (reading the viewer
  pauses meanwhile, so order holds) while media keeps running; 10 s of no
  room ends the socket `tunnelFailed`. The `viewers` count in `state` is this replica's. An open
  socket, watching or driving, keeps the computer awake (`in_use.rs`).
  Before the first frame the socket wakes a hibernated computer
  (`state.waking`). One driver lease per computer, renewed by driver input at
  most every 15 s; a take-over by the same user moves it to the new socket,
  `state.drivingHere` says which socket holds it, and any socket of the
  driver may hand back. `media.rs` `VncMedia` relays raw RFB from Xvnc (5901)
  through `rfb.rs` `RfbGate`, which drops input unless this socket drives
  before its lease's expiry, keeps SetEncodings to what `RfbServerFilter` can
  frame (Raw, CopyRect, ZRLE and pixel-free pseudo-encodings; no
  ExtendedClipboard, so the clipboard is plain Latin-1), speaks RFB 3.8 and
  32-bit true-colour pixels only (any other SetPixelFormat closes it),
  and fails closed on anything it can't parse; `RfbServerFilter` frames
  Xvnc's side without decoding pixels and drops ServerCutText unless this
  socket drives (Xvnc runs with `-SendPrimary=0`); a driver's is held whole
  (at most 1 MiB, longer ones dropped) and passes only once
  `clipboard_secrets.rs` asked the guest whether a vault secret is on its
  clipboard (a mark under `/home/macro/agent/state/shared/clipboard-secrets`
  whose Unix time is still to come, which the teammate's secrets capability
  writes for the whole time it serves one; a check that fails or takes 3 s,
  or a mark that isn't a number, counts as a secret), the frames behind it
  waiting meanwhile (span `computer.screen.clipboard`); typed `input` goes through
  `RfbInjector`'s own RFB connection (handshake and each input bounded to
  10 s; its tunnel opens in a task of its own, bounded by the tunnel's 20 s
  ready timeout, so a connect given up never drops a guest program before
  its reaper exists; a connect is bounded by the lease's end and
  followed by one read of the lease, so input goes in only while it is still
  this socket's unexpired drive; each send is bounded by the lease's end). A drive that ends while the guest's
  clipboard is held drops it. Xvnc is reached only by a `socat`
  tunnel over `tunnel.rs` `GuestExec` (the operator's `Fleet::exec`,
  implemented in `computers.rs`). The Bash wrapper marks the helper pid
  before it starts, and maps a refused loopback connection to a reserved
  exit status. Only RFB bytes follow the marker on stdout. A tunnel still
  running 2 s after its session closed is killed (on the
  computer tasks' tracker, only if the pid is still that socat). When
  media stops short, the operator says whether the computer runs, which
  picks `computerOff` or a named error (`tunnelFailed`, `sourceUnavailable`).
  Screens count as in use for hibernation (`in_use.rs`); relief reads that
  before it suspends, with no lock against a screen opening meanwhile, so a
  screen opened in that window sees the computer go off and wakes it when
  opened again. Before a take-over counts, `guest_files.rs` tells the agent
  (`TELL_SCRIPT`): `state/screen-drive.json` (drive id, the driver's display
  name, when; on hand-back also when and the note) then `state/screen-driver`
  (`human:<driveId>:<takenAtMs>`). The agent is never frozen: its runtime
  (`packages/teammate/behavior/capabilities/screen`) refuses its own computer
  use while a person drives, gets the take-over and hand-back as events, and
  keeps running. Before the records, `TELL_SCRIPT` creates
  `/run/macro-agent-screen/driver` (the hand-back removes it; an agent's
  computer where it can't refuses the take-over): the guest's
  display gate (`nix/macro-box/files/macro-agent-xgate.py`), which every X
  client of the agent goes through, drops their input while it exists, so
  not even a Bash `xdotool` reaches the display, and the browser's DevTools
  gate (`macro-agent-cdpgate.py`) refuses DevTools input calls while it
  exists. Those gates are the enforcement; nothing freezes the agent. A tell
  that fails or takes over 15 s refuses the take-over with
  `agentNotPausable`; a guest without the agent's state directory (not an
  agent's computer) has nothing to tell. A take-over whose access check fails
  answers `takeOverUnavailable` and keeps the socket. The hand-back's files
  are written off the request path: only each computer's latest change, a
  few computers at a time by one worker, and never over a newer take-over's
  files, the gate's driver file among them (`RELEASE_SCRIPT` checks the
  advisory still names its drive). It also keeps `state/harness-id`
  (written from `sign_in_ahead.rs`). Each replica runs `ScreenService::reap`
  every minute (lapsed leases nobody read).
  Spans: `computer.screen.ticket`/`.session`/`.wake`/`.tunnel`/`.tell`/
  `.driver_file`, and `ScreenService::reap`'s per round.
- `src/computers/claude_expiry.rs`: the notices of the operator's
  `ClaudeSignIns` pass (every 60 s), whose sign-ins come from
  `hosted_runtimes::outbound::pg_sign_ins::PgClaudeSignIns` (active Claude
  logins with signer, `expires_at` and last notice, through harnesses'
  repository; the status pass lists awake computers with
  `ComputerOperator::awake_computers`); `IngressClaudeSignInNotices` addresses the team's owner and
  admins (`teams`) and sends `agent_sign_in_expiry` (agent `claude`; inbox, gateway, push)
  on the harness entity, with an id derived from harness, sign-in, stage and
  expiry so replicas and retries never notify twice.
- The operator's `SetupNotices` port is `IngressSetupNotices` in
  `crates/team_agents` (`outbound/setup_notices.rs`), shared with the auth
  service's agent ready notice; see that crate's `AGENTS.md`.
- `src/public_mcp.rs` + `src/public_mcp/`: public workspace MCP and OAuth;
  reuses the harness tool context and retains bearer authentication. Wherever
  the harness can run code, every client but ChatGPT gets only
  `ExecuteCode`/`DescribeCodeTools`/`ReadCodeDocs` on `tools/list`
  (`tool_service.rs`) and can call only those; a native tool named directly
  is refused. ChatGPT gets the
  direct tools: its plugin directory refuses generic executors.
  The server instructions follow the same mode on every handshake
  (`initialize`, and the 2026-07-28 revision's `server/discover`, which
  rmcp would otherwise answer from `get_info`'s direct-tools text). The
  supported protocol revisions are capped at `NEWEST_PROTOCOL_VERSION`;
  raising it requires teaching `every_handshake_describes_the_listed_tools`
  the new revision's handshake.
  A call carrying an agent session's provenance (`ManagedAgentSession`, a
  sandboxed runtime's `macro` server) in a dialect turn
  (`CodeModeSurface::kinds`: `OwnerCodeModeKinds`, the session code mode's
  `CodeModeKinds` with the session owner's flag, never the caller's; an
  unreadable session counts as gated) gets none of the three code tools, and
  its instructions say so: they are left off `tools/list` and refused,
  pointing at `macro_internal.ExecuteCode`, so a session with agent
  permissions has no ungated TypeScript path. Calls without session
  provenance stay TypeScript.
  Public `ExecuteCode` keeps each run's module for a day in the shared
  Redis (`src/code_mode/user_programs.rs`, keyed by execution, the user
  checked on read), so a later call can `revise` it.
  `src/code_mode/ui_commands.rs` carries `macro.ui.open`: turn facts from
  the session repo, Redis budgets and
  the gateway `ui_command` send.
  `src/code_mode/connected_apps.rs` serves a running execution's
  `macro.connectedApps` through the in-process egress service, listing the
  apps its agent was given from the connectors (`EgressProvisioner`), and
  runs `discover`/`addServer` as the `DiscoverConnectors`/`ConnectMcpServer`
  tools (a refusal answers 400, a missing or failing connectors service
  5xx); a scoped
  session's code is refused it, and its turn calls no remote MCP tool
  directly either (`ScopedToolGate::refuse_remote_mcp`). The actor MCP
  transport is wrapped in `agent_egress::outbound::budgeted_mcp`, so each
  account's calls to an app are paced; a call still rate limited answers
  HTTP 429 to the SDK, which throws.
  Code execution's destination list in `src/code_mode.rs` (`SdkHost`) also
  includes the configured editing worker, whose comment-mark endpoint requires
  a scoped document token; this does not grant permission to edit document
  content. The test `every_sdk_host_holds_a_scoped_credential_to_its_scope`
  fails for a host the SDK can reach (`code_mode_assets::HOSTS`) that isn't
  an `SdkHost`, and records how each host's service holds a scoped session's
  credential to its scope: `propagate`, `enforce_signed_scope`, or no Macro
  credential accepted. A new host picks one before it ships.
  `src/public_mcp/analytics.rs` sends PostHog `$mcp_initialize` /
  `$mcp_tool_call` events (PostHog MCP analytics schema) in the background,
  with the user's team as the `team` group. At most 64 sends run at once
  (more are dropped) and each user's team is cached for 10 minutes.
- `src/cognition/`: existing chat, completions, and integrations; the library
  also exports their OpenAPI document.
  `src/cognition/service/integration_analytics.rs` sends PostHog
  `integration_connected` / `integration_disconnected` (`connection_type`
  `app` or `mcp_server`) from the `/connectors` routes' and callbacks' hooks
  wired in `src/cognition/server.rs`; removing an agent's connections sends
  one `integration_disconnected` per connection removed, also when another
  one fails to go.
  `src/cognition/api/confirmed_actions.rs` runs a confirmed tool as the
  caller: `POST /cognition/email/send-confirmed` (`SendConfirmedEmail`, the
  SDK's `email.sendConfirmed` and `EmailMessage.forwardConfirmed`) and
  `POST /cognition/calendar/events/create-confirmed`
  (`CreateConfirmedCalendarEvent`, `calendar.createConfirmed`): the only
  immediate send or create open to an agent's program besides a review.
  A scoped hidden session's chat messages and structured completions take
  no tools (`tool_selection::tools_refused_to_current_session`): tools run
  with the person's full access, past the scope its credential carries.
- `crates/web_search` owns `POST /web/search` and `/web/fetch` (mounted in
  `src/cognition/api.rs`, rate limited per user through cognition's Redis) and the
  `WebSearch`/`WebFetch` tools; `TAVILY_API_KEY` comes from Doppler `shared_ai`.
- `crates/universal_input` owns Command K's authenticated `/universal_input/classify`
  and `/universal_input/extract` routes, mounted directly by `src/api.rs`. The root
  composes staged search type/field extraction and Clairic content extraction
  with Nemotron temporal extraction and the shared admission/usage services.
  It also mounts the internal `/universal_input/thread-due-date` route, which reads
  a thread's due date for `email_focus_worker` and meters it as `EmailFocus`.
- `src/scheduling.rs`: routine HTTP routes and background scheduling;
  domain/adapters live in `crates/scheduled_action`. Its run observers send
  `routine_run_finished` analytics and, for every run but one its owner
  stopped, an inbox-only `routine_run_finished` notification to the owner
  (`src/scheduling/routine_run_notifications.rs`), which names a
  sub-routine's run "<name> · from <parent>" and, for a run refused for a
  disconnected app, the apps to reconnect (`appsToConnect`). Every instance listens for run
  stops (`listen_for_stops`) and shares one `RunStops` between the executor
  and the service. `with_run_sessions` hands the
  scheduler the code-mode invocation lookup so a routine an Ask AI step's
  session creates becomes its run's sub-routine. AI drafts routines
  (`POST /scheduled-actions/drafts`) in a hidden session of the in-process
  agent, which runs a background session given instructions at low effort
  and delivers its replies unseen (`containers.rs`, `reply_delivery`).
  Before the session starts, a fast call on the router names what the
  words refer to (`src/scheduling/routine_drafting.rs`:
  `RouterDraftModels` admits and bills it as the person's automation
  usage), and `SearchNames` looks channel, folder, document and task
  names up with the existing name search (document storage's
  `/internal/search` and `/internal/search/channel/name`, exact match, as
  the person, five-second timeout), comparing names exactly itself. A
  name whose search fails, runs out of time, or has more hits than one
  page (newest first) without two exact matches goes to the session,
  which also looks up the other kinds. `routine_code.rs` gives the
  session each SDK area it needs
  (`area_reference`: the area's index, guidance and declarations from every
  namespace in the topic, then the generated types they import). `scheduling.rs` composes the drafter
  after the service with its
  `scheduled_action_draft` store, the session drafter's check lookup
  (`CorrelationSessions`) and activity (`ActivityCreations`), and the
  sweep of drafts a stopped process left.
  Background drafts (`/scheduled-actions/draft-jobs`, `DraftJobs`) run on
  the scheduling `workers` tracker under `stop_workers`, so shutdown fails
  the ones still drafting as interrupted within `SHUTDOWN_TIMEOUT`; they
  share the draft store, push `routine_draft_update` through the connection
  gateway, and the same minute's sweep fails drafts whose replica died.
  Code runs (session, public MCP and routine steps) reach the SDK hosts
  through the runner's loopback forwarder for users with the PostHog flag
  `enable-code-execution-egress-proxy` (`code_mode::EgressRollout`); with no
  flag client, the flag off or the flags unreadable, they go directly. The
  answer is cached per user for 60 s (10 s after a failed read), so a run
  doesn't wait on PostHog (span `code_execution.egress_flag`, `cache`).
  Routine code steps run through `src/routine_code.rs`,
  on routines' own Deno executor (own slots, CPU limit, lower priority) and
  type checker, with a token for the owner's access (`mint_for_routine`):
  attributed to Macro acting for them, or, when the routine sets
  `dangerously_operate_as_user`, to the owner with no agent badge. Every such
  token carries the routine id, which the events its writes produce keep, so
  they never start routines. A dry run's token (a code upgrade's check of a
  rewritten step, at run time or in the startup sweep) also signs the
  `dry_run` scope (`routine_claims`), so every SDK host refuses its writes
  even when code gets past the dry run inside its process.
  Entity knobs' items are checked as the owner on save, and in a run when
  the first code step that uses each starts (`KnobEntityAccess`, people through notifications' user check, and
  trash and a task's subtype through `RoutineLiveItems` in
  `src/scheduling.rs`).
  Routine suggestions (`src/scheduling/routine_suggestions.rs`) read the
  newest 100 messages (labels, 500-character snippets) through
  email_service's internal recent-messages route, and at onboarding with
  `routine-suggestions-find-work` on the last 30 days of it and of the
  person's sent mail (`folder=sent`)
  for finding the work in it (`RouterWorkModel`, a structured completion
  recorded as the first drafting session's non-billable usage), the person's connected
  apps (`routine_sessions::RoutineConnectedApps`, which also checks a
  routine's required apps, compared as `ConnectorId`s so an alias is its app), and whether CRM's company tools would let them add a
  company (a team, and CRM access in it). Generations (`crates/suggestion_generation`) run their
  suggestions and routines sessions hidden on the free tier's model, each kind
  gated on its flag (`enable-suggestions`, `enable-routine-suggestions`).
  `scheduling.rs` sweeps generation sessions a stopped process left open
  every minute and starts nightly generations every five minutes, once the
  process is ready.
  Accepted background prompt suggestions run in hidden, billable sessions of the
  in-process Macro agent (`SuggestionRunSessions` in `scheduling.rs`, which reads
  every page of a session's activity for what it created, each item once). Runs
  move from their sessions' lifecycle events and a reconcile sweep every five
  minutes. Reply suggestions read who they wait on from their email thread or
  channel message through `ItemReplyWaits` (`crates/suggestions`), built over
  the email repository and the shared pool. The suggestions routes are served
  here too, and `scheduling.rs` runs
  suggestions' resolution consumer (group `suggestions-resolution`) and runs
  consumer (group `suggestions-runs`, both `crates/suggestions`) beside the
  event intake, under the same readiness gate and shutdown.
  A routine's code steps are checked together, one file each; the owner's
  time zone for `run.timezone` comes from `calendar_events`' resolver, their
  calendar settings' default, else their primary calendar's
  (`CalendarTimeZones`).
  `start_task_dates` runs the task date timer (`crates/task_date_firings`,
  adapters in `src/scheduling/task_dates.rs`) beside event intake and under
  its gate: its
  consumer (group `task-date-firings`) on `stop_consumers`, its sweep on every
  instance on `workers`, both after the listener is ready. It reads a task
  through the document repository and the properties repository by id
  (`PgCurrentTasks`) and an owner's zone through the same `OwnerTimeZones`
  port as code steps (`owner_zones` in `lib.rs`, one place to swap the
  resolver), and hands arriving dates to `RoutineTaskDates`.
  A step waits up to five minutes for one of `ROUTINE_CODE_SLOTS` before its
  credential is minted, so its token and 30-second limit start when it runs;
  a step that never gets one fails with "Macro was busy running other
  routines".
- `src/preview.rs` + `src/preview/`: preview control routes, public HTTP and SSH listeners;
  lease/ticket and authorization logic lives in `crates/agent_preview`. The shared
  pool stores replica ownership and credential hashes; startup and ten-second
  heartbeats register this process's private HTTP address for direct forwarding.
- `src/agent_git.rs`: agent teammates' workspace repos (`crates/agent_git`)
  under `/agent-git` (smart HTTP plus the internal create/ensure/delete API;
  `AgentGitServiceUrl` points here), merged outside the gzip layer. Storage
  is EFS at `REPO_STORAGE_ROOT` (`/data/agent-git`, the
  `agent-harness-service` stack's file system and access point), chosen
  because it is the simplest store git can use directly that both replicas
  share. Each repo's push budget is a row in Postgres and each receive-pack
  (and create/ensure/delete) holds a per-repo Postgres advisory lock, so the
  replicas never interleave writes to one repo; git's lockfiles on EFS are
  the second guard. Startup fails without git and `git-http-backend`, or
  without the directory; shutdown drains running git processes for up to
  8 s. Config: `REPO_STORAGE_ROOT`, `MAX_REPO_SIZE_BYTES`,
  `PUSHES_PER_MINUTE` (required; locally the `agent_git_repos` compose
  volume and 500 MiB / 30).
- [Consolidation guide](../../docs/guides/consolidate-agent-services.md):
  Doppler migration, retirement order, OAuth provider cutover.

## Scope

- Owns: the deployed process wiring every agent-session domain crate
  together — not the domain logic itself, which lives in `crates/agent_harness`,
  `crates/agent_session`, `crates/agent_changes`, `crates/agent_egress`,
  `crates/folds/agent_fold`, `crates/agent_inmem`, `crates/agent_trigger`.
- Not here: coding-agent business logic for a specific runtime (e.g. Cursor
  API calls) → `crates/codex_connection`, `crates/codex_cloud_agents`.

## Recipes

- Add a new agent-session route: the owning domain crate's `inbound::axum_router`
  → mount it in `src/api.rs`.
- Add a new model/runtime provider: `src/model_providers/<provider>.rs` →
  `src/model_providers/mod.rs` → wire into `src/lib.rs`.
- Inspect a session's protocol log: `just session-log <channel_id>`.

## Tool contracts

- Internal session tools require explicit `acting_as`, resolved by the shared gate, plus existing owner/edit authorization. SDK executions choose one account for the whole program; review decisions use the saved acting account. Keep their restricted prompt/stop route separate from human approval controls.
- An import review's draft is `{source, excluded, shared, personal}` (`source` is `notion`, `linear`, `jira`, `hubspot`, `attio`, `asana`, `clickup`, or `google_drive`): the rows the owner left out and the rows whose sharing they flipped, passed to `start_workspace_write` as `NotionWriteChoices`.
- One `ai_tools::ImportJobs` serves the whole process: session tools, public MCP, and `cognition::build` (the `/import/*` routes and the only stalled workspace-import sweeper, which adopts Notion, Linear, Jira, Asana, ClickUp and Google Drive runs) share it, and `run()` in `lib.rs` hands running imports over on shutdown (`ImportJobs::hand_over`).
- The import service registers read-only Notion, Linear, Jira, Asana, ClickUp, HubSpot, Attio and Google Drive readers over the connectors' API connections, the shared CRM writer (`ai_tools::CrmRecordWriter`, used by every CRM source) and Drive's document writer, wherever it is built (`cognition/server.rs` and `ai_tools::build_context`, which public MCP reuses), with `ai_tools::import_rollout` deciding imports still behind a rollout flag (Asana's, ClickUp's and Google Drive's). `importable_apps` lists Google Drive's REST API as importable only where `enable-google-drive-import` is on (`Importable::with_flagged`, read per user through the connectors router's `with_import_flags`); elsewhere Drive stays an agent-led MCP import. Authenticated `/import/workspaces/{source}` report and `/cancel` routes serve the shared review card; `/import/notion` remains for existing clients. Workspace tools stage reviewed plans; they never write upstream.
- The agent approves a presented review after its account holder says yes in chat by submitting it with `DecideReview`: `Actions::session` reports the turn's prompter from `agent_session.turn_prompter`, and `approvable` refuses an import whose plan is not `ready` for that review.
- Presenting an import review ties its plan to the review and the session (`attach_workspace_review`); the import then produces `import.planned` and `review.settled` for that session itself, in the run's transaction (`crates/import`). A run that is not planning or ready is refused before the review is saved (`ReviewActions::presentable`, from the run's report) and again when it is attached (`ImportError::RunNotReviewable`, answered as `CodeModeError::Unpresentable`, which dismisses the saved review); the agent is told why instead of an empty card being shown. `start_import` maps the write fence's refusal (`start_reviewed_write`) and a start that failed before anything changed (`ImportError::NotStarted`) to `CodeModeError::NotApprovable`; any later failure may have started the write, so it stays an unknown outcome.
- The owner connecting an app a session asked for produces an `app.connected` event (`agent_harness::domain::app_connections`).
- `src/code_mode/review_origins.rs` (`StoredReviewOrigins`, wired with `with_review_origins`) tells the harness which turn was running when a review was created (`ReviewRecord::turn_id`, from `ReviewSession::active_turn`), who decided it, and whose account it uses, so a wake the owner's own review decision or import plan caused can act for them (`agent_harness::domain::owner_wakes`).

The composition root wires `PgExternalReplyStore` into the harness and recovers
unfinished external chat replies alongside conversation recovery every ten seconds.
Both the backend and macrod's source-message action IDs are required for replies
from newly triggered external chat turns to finish in their channel threads.

The cancellable, tracked notification worker calls `recover_notifications`
every two seconds. It routes delivery and acknowledgments through each
session's serialized worker. Internal producers use
`POST /agent-sessions/internal/notifications`; only internal credentials may
produce events, independently of public session control.

The composition root sets the harness's fan-out slot store (`PgFanoutSlots`,
`MAX_LIVE_FANOUT`) and runs `wake_waiting_sessions` every five seconds, which
wakes the sessions in agent teammates' chains that wait for a slot
(`crates/agent_harness/AGENTS.md`).

## Canvas media

- `RenderCanvas` promotes only its explicit top-level `modelMedia` contract to at most two bounded native PNG blocks; pixels are removed from text and structured JSON, nested scene media is never promoted, and this adapter never fetches image URLs.

## Checks

- `cargo test -p agent_harness_service` (`SQLX_OFFLINE` unset). Add
  `-- --include-ignored` with Deno 2.9.6 on `PATH` for the real-runtime
  routine code tests.
- `just check` (`SQLX_OFFLINE=true cargo check`).
- `just run-local` — needs `DAYTONA_API_KEY`, `DAYTONA_SNAPSHOT`,
  `GITHUB_TOKEN` in the environment or a local `.env`.

Code-mode credentials sign the session bot for SDK attribution and the selected
user for API authorization; owner approval is required only for cross-account
access. Lifecycle, runtime provider connections, billing, and memory stay owner-scoped.

## Configuration and lifecycle

`POST /runtime/telemetry-assertion` (also under `/agent-harness`) uses the
existing harness-only authorization policy. It signs 15-minute Ed25519
assertions for the macrod log intake, using the active harness's computer
binding when present. Without `MACROD_TELEMETRY_SIGNING_KEY`, the route is
unmounted. Provision the matching Worker public key before activation.
Set `MACROD_TELEMETRY_SIGNING_KEY` and `MACROD_TELEMETRY_SIGNING_KEY_ID` in one
change. The service will not start with a key and a missing or invalid key ID.

Computer fleets require `COMPUTERS_CONTROL_PLANE_ID` whenever `COMPUTERS_FLEET`
is `firecracker` or `docker`. Omit the selector and fleet settings when no fleet is attached;
`disabled`, blank and unknown selections are invalid. PostHog
`enable-macro-computers` remains the only product rollout gate; dev may add
`COMPUTERS_ROLLOUT_ALLOWLIST` (Macro user ids admitted without it; refused in
production).
Read the stable identity from Doppler in deployed environments; local stacks
explicitly set `local-<instance>`. Distinct control planes sharing a host
must use distinct identities; replicas of one control plane share an identity.

An enabled fleet also requires `COMPUTERS_IMAGE` and `COMPUTERS_AGENT_IMAGE`; how
far each host is overcommitted is its own row's settings
(`docs/runbooks/computer-overcommit.md`).
The computer operator leases service-only runtime update requests (an
operator's, through `/internal/runtime-updates`, and release rollouts') and runs the fixed guest helper as root: through
the existing Firecracker mTLS identity, or `docker exec -u 0` on a local
Docker computer.
See the [rollout runbook](../../docs/runbooks/firecracker-computers-rollout.md).

Firecracker additionally requires `COMPUTERS_FIRECRACKER_CLIENT_CERT` and
`COMPUTERS_FIRECRACKER_CLIENT_KEY`, the mTLS identity every host agent trusts; each
host's endpoint and pinned certificate are on its row. Docker additionally requires
`COMPUTERS_HOST_NAME`, `COMPUTERS_DOCKER_MEMORY_GB`, network and enrollment directory.
Missing values fail startup with the variable name; fleet-specific values are required only for that fleet.
Local orchestration supplies every value explicitly for each fleet; see
[required variables and local values](../../docs/development/running-locally.md#macro-computers).

All feature configs read the same harness `APP_SECRETS_JSON`; the harness
Doppler validation binary validates each config. Stable public origins resolve
once at startup through `macro_service_urls`: `McpPublicUrl` preserves the
`mcp-server[-dev].macro.com` OAuth identity, `CognitionPublicUrl` preserves
`document-cognition[-dev].macro.com` integration callbacks, and `AppServiceUrl`
supplies browser links and preview form origin. Preview control accepts the
`PreviewGatewayUrl` host (plus app/loopback hosts locally). Use process-level
`OVERRIDE_*` values for local instances; each computer enrollment carries a
typed `Deployment` resolved from this process's `macro_service_urls` values
(`computers::ServiceDeployment`) when it is issued. The shared gateway preserves the public
hostnames and internally rewrites cognition paths. `PREVIEW_DOMAIN` and
`PREVIEW_SSH_HOST` remain infrastructure-generated Doppler settings. Legacy
`MCP_PUBLIC_URL`, `MCP_CLIENT_PUBLIC_URL`, `PREVIEW_APP_ORIGIN`, and
`PREVIEW_CONTROL_HOSTS` values are retained only for old-image rollback; new
code does not read them. `POSTHOG_API_KEY` and `POSTHOG_HOST` drive
feature flags and the MCP and integration analytics; when the key is unset,
analytics are off and routine template publishing, reads, and activation are
disabled. Scheduling wires the per-user `enable-routine-sharing` PostHog gate;
owner unsharing and already activated routines remain available.
`AUTHENTICATION_SERVICE_SECRET_KEY` is required in harness, cognition, and
scheduling configs regardless of billing flags. It is a Secrets Manager name
in deployed configs and a direct key locally. Resolve it for the harness, cognition, and
scheduling configs before building authentication service clients; the task
role must allow reading its ARN.
In deployed configs, `DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY`
is cognition's Secrets Manager reference; AI tools resolve the separate
`DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY_SECRET_NAME` reference.

The binary allocates with mimalloc (`#[global_allocator]` in `src/main.rs`):
glibc malloc kept freed memory resident as fragmentation under this
workload. Tests and the library keep the system allocator, so the allocator
stays in `main.rs` while everything else lives in `src/lib.rs`.

`AGENT_SESSION_IDLE_TIMEOUT_SECS` (default 900, so no Doppler key) is how long
a session's command worker waits before it releases a quiet session from
memory and exits; lower it only to exercise the release end to end. Values
below 30 fail startup.

The shared Postgres pool defaults to 30 connections (`DATABASE_MAX_CONNECTIONS`).
Computer lifecycle observations use one additional dedicated lock connection per
replica. Serialize connect/disconnect effects by harness across replicas and check
durable live connections before emitting a disconnect, so an old socket cannot
mark its replacement offline. Keep this lock pool separate from repository pools
to avoid exhausting the connections needed inside the guarded operation.
Harness presence lease renewals use one more dedicated connection
(`harness_bindings.rs`, each renewal bounded to 5 s), so a starved shared pool
can't lapse the leases of live harnesses. A renewal cut off by that bound closes
its connection instead of returning it: sqlx's unbounded return ping would let a
silent socket hold the only slot.
Routine dispatch waits for the shared HTTP listener and calls its loopback
address, avoiding an ALB/self-startup race. Shutdown stops scheduling intake and
cognition workers before draining sessions and pending publishes. Preview
listener failure shuts down the process so ECS can replace the task.

## Gotchas

- Keep computer domain IDs and harness IDs typed in `computers.rs`; unwrap only when calling the existing harness registry or SQL boundary.

- Keep two tasks and rolling replacements in both environments. Preview
  control uses shared Postgres state. SSH claims a tunnel owner; browser HTTP/WS
  forwards directly to that owner. Keep preview security-group self-ingress on
  TCP 8111 so peers can connect; live SSH handles remain local to each process.
- Two managed bots run on different runtimes: `@coder` (`HARNESS_BOT_ID`) in a
  Daytona sandbox, `@macro-new`/`@macro` (`INMEM_BOT_ID`) on the in-process ACP
  runtime — check which one a bug report is about before debugging containers.

- Analytics record the tool name, outcome, duration, and client headers only;
  never add tool arguments or results to them.
- Public MCP tool calls run for the `ToolCaller` the bearer middleware
  (`mcp_auth_proxy`) attached, and a call without one is refused: `Agent` (a
  Macro API token's signed `agent_id`, which egress mints from the session's
  `agent_session.bot_id`) writes as that agent, under the bot's own name (read
  per call, so its document edits label their live cursors with it);
  `McpClient` (OAuth) writes as the Macro bot labelled with the client's name
  (shown as the author); `ApiKey` writes as the Macro bot. Public `ExecuteCode`
  builds its context per call from the caller and signs the same attribution
  into its SDK token: the agent, or the Macro bot plus the client name as
  `agent_via`. The OAuth broker signs the same Macro bot attribution into the
  tokens it issues for the ChatGPT MCP Worker's resource
  (`McpChatgptServiceUrl`; `public_mcp/macro_api_tokens.rs`). Never read a bot
  id or client name from the request itself.
- The public MCP server is stateless, so tool calls carry no `clientInfo`; the
  client is identified per call by its `User-Agent` / `x-anthropic-client`
  headers and per session by `$mcp_initialize`.
- Each public tool call runs in a `public_mcp.call_tool` span (tool name, mode,
  caller kind, outcome) carrying only opaque caller ids: `fusionauth_user_id`,
  the OAuth `mcp.client.id` and registered `mcp.client.name`, or `agent_id`,
  from `mcp_auth_proxy`'s `McpCallerIds`. Never put the Macro user id, an
  email, on it. Span-reading tests share `test_spans::exported_spans()`, the
  binary's one global subscriber.

Local MCP uses both configured egress addresses in the in-process catalog;
the public MCP transport permits its typed service hostname as well as its
public hostname. Internal MCP also permits the configured local computer egress
bridge hostname, preserving Host validation for other origins.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/config-and-service-urls.md`

- Code-mode credentials create durable per-invocation agent correlation; the final merged HTTP router validates incoming attribution before handlers.

- `harness_bindings.rs` resolves runtime routing through the harness, bot assignment, and session lookup ports; each owning crate reads its own table.

Hosted computer Claude account requests require the operator-derived
`FleetAttachment` after the existing rollout and Manage authorization (on a
computer, the team's owner and admins); no
attachment answers typed 503 before any command. macrod ingress keeps its
existing authorization.
Authentication checks the owning hosted host heartbeat per request, so its
attachment observation can briefly differ from this service's operator presence.

Import review actions reconcile external dependency defaults through the import
service before saving. Record offered exclusions only after the review save
succeeds. At approval, call `approve_workspace_dependencies` with the saved
draft; it replaces review-scoped inclusion facts before starting the write.
Do not compute or pass a second dependency whitelist: the domain reads the
current review’s persisted consent on start and resume. The import domain owns consent, retry and source-stop policy;
the host never queries import tables directly.
