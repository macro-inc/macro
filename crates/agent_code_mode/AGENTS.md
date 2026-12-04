# Agent code mode

## Scope

Execution credentials carry the authenticated session bot for SDK message
attribution while using the explicitly selected `acting_as` account's API
permissions. Credential issuance resolves and approves that selection before
minting. ExecuteCode requires the originating prompt’s `turn_id`; admission and
credential approval must reject a replacement turn before adopting its account.
Saved execution retries must match the actor selection, the original
turn, the language and the module, so a later requester cannot inherit an earlier
execution result.

Owns session-authorized code executions, user-scoped executions for the public
MCP, SDK documentation selection, saved execution records, and durable review
stacks. Process isolation belongs to
`crates/code_execution`; session presentation belongs to `crates/agent_session`.

## Start here

- `SKILL.md`: the agent-facing TypeScript contract and examples. Every
  whole-program example here, in `src/inbound/toolset/guides/` and in SDK
  `@agent` guides and the compose-routines skill is fenced `typescript` and
  must type-check (`every_documented_example_type_checks`, which CI runs with
  the Deno tests). The suggestions brief's programs are checked by the
  harness's `suggestions_brief_programs_type_check`.
- `src/domain/service.rs`: execution admission, identity and persistence; tool
  receipts include observed SDK activity for inline conversation snapshots.
  Session and user runs type-check the program (`check_program`) before
  credentials are issued, so a program with type errors never asks the owner
  for approval or gets a token.
  A session call names its module by `source` or by `revise`
  (`Program::Revision`): edits to the module an earlier execution of the same
  session saved, applied by `Revision::apply` (each `old_text` exactly once)
  before validation, so a fix sends only what changed. The record keeps the
  revised module as its source. Only a TypeScript (`ExecuteCode` in a
  TypeScript turn) program takes `revise`: the dialect's `ExecuteCode` sends
  its whole program, and a revision of a JS tools execution is refused.
  A session program may return up to two SDK images (`images: [await
  canvas.render()]`); records keep only their static file ids, and every
  receipt (a saved retry too) loads their PNGs through the `ModelImages` port
  into a top-level `modelMedia`, which `agent::tool_media` turns into image
  blocks as it does for `RenderCanvas`. The harness adapter is
  `agent_harness_service/src/code_mode/images.rs`.
- `src/domain/user.rs`: `UserCodeMode`, runs as an authenticated user with no
  session, journal or reviews; shares outcome validation with the session path.
  It takes `source` or `revise` like a session call: each run mints an
  `executionId` and keeps only its module, under the user, through the
  `UserPrograms` port (harness adapter
  `agent_harness_service/src/code_mode/user_programs.rs`, Redis, one day).
  Keeping it is best effort: the run goes ahead without it, and a revision
  of a module not kept (expired, or another user's) is refused.
- `src/domain/reviews.rs`: review revisions, claims and outcomes. Normalize
  pending import dependency defaults before saves and refreshed reads; only
  successfully saved exclusions establish per-dependency review scope. Never
  infer inclusion from an older draft's missing exclusion id.
  `src/domain/reviews/drafts.rs` holds the typed drafts and results: items
  keyed by kind, reusing `SendEmail`, `CreateCalendarEvent` and their
  responses, and the import plan selection. Decoding is the only validation
  (`decode`, location-only errors); value constraints are nutype newtypes.
  Submit refuses incomplete drafts (no recipients, no title, ends before it
  starts) before claiming the batch.
  `decide_for_session` (the `DecideReview` tool, `inbound/reviews.rs`) is the
  agent deciding on the account holder's word in chat: a turn they prompted
  (`PrompterKind::User`), never a System turn or a Program turn (a program
  prompted it, or rewrote the queued prompt, or a routine step ran it; per
  `ReviewSession::prompter`), and a Submit only once the action is
  `approvable`.
  A new review records the turn running when it was created
  (`ReviewRecord::turn_id`, from `ReviewSession::active_turn`, never from the
  caller; kept out of the API schema), which the harness reads to let a
  decision on a draft the owner's own turn asked for act for them.
  An import review only starts its write: its `review.decided` is quiet, and
  its `review.settled` comes from the import when the write ends; only an
  import that could not start settles here.
- `src/domain/reviews/views.rs`: a view is a review with nothing saved.
  `POST /agent-sessions/{id}/views` (`execution.views.present`) shares the
  review's authorization, decodes the view with `dynamic_ui::decode_view`,
  and streams it as a completed `PresentView` call (`view_<id>`) through
  `ReviewActions::present_view`. There is no `PresentView` tool: ExecuteCode's
  description carries the view schema and when to present one.
- `src/domain/connected_apps.rs`: a running execution's connected apps
  (`macro.connectedApps`). `GET|POST /agent-sessions/{id}/code-executions/{execution}/connected-apps…`
  admits only a running execution of the session's current turn, called by
  the account that execution was approved to act as; the harness adapter
  (`agent_harness_service/src/code_mode/connected_apps.rs`) lists the apps the
  session's agent was given (`EgressProvisioner::advertised_all`) and calls
  them through `agent_egress`'s `SessionMcpExchange`, so credentials never
  reach the sandbox. In a turn someone other than the owner prompted, each
  call spending the owner's access is held for the owner's approval
  (`OwnerApprovals::hold_in_process`), like a direct MCP call. `discover`
  and `servers` serve `DiscoverConnectors` and `ConnectMcpServer` through
  the native tool gate, so both tools are in `covered_by_code_sdk`.
  `CodeModeError::ConnectedAppRateLimited` (HTTP 429 with `Retry-After`) is
  a call egress's budget (`agent_egress::outbound::budgeted_mcp`) could not
  get through; it did not run.
- `src/domain/teammate_apps.rs`: an agent teammate's own connected apps,
  outside any session. `GET|POST /teammates/me/connected-apps…`
  (`src/inbound/teammate_router.rs`) admits only a teammate's own account
  (`Teammates`, over `team_agents`) and calls through `agent_egress`'s
  `AccountMcpExchange` (harness adapter
  `agent_harness_service/src/code_mode/teammate_apps.rs`): nothing is held
  for approval, since a teammate spends only its own connections. Search is
  `connected_apps::search_across`, shared with executions. Failures answer
  an `ErrorResponse`.
- `src/domain/ui_commands.rs`: a running execution's `macro.ui.open`.
  `POST /agent-sessions/{id}/ui-commands` admits the same way connected apps
  do, then sends only for a turn a person prompted from an app tab
  (`TurnPrompter.client`); system turns, routines, triggers, channel
  mentions and prompts typed on mobile (the web app sends no tab there)
  answer `no_client`. The path must match `navigable_routes.json`,
  generated from the web route table by
  `apps/web/src/features/agent-navigation/core/navigable-routes.test.tsx`
  (`UPDATE_AGENT_ROUTE_TABLE=1` rewrites it; never edit it by hand). The
  table leaves out debug views, which only some builds register; their paths
  fall to the closed `:type/:id` branch. A sent path keeps only the pane's own
  `s0.` search: unprefixed hand-off keys such as `whatsappPairing` are
  dropped, so a command never starts what a link from outside the app does.
  Budgets (5 commands and 3 panes a turn, 30 a person a minute) live in Redis; the
  harness adapters (`agent_harness_service/src/code_mode/ui_commands.rs`) send a
  `ui_command` frame to `user/{prompter}` through the connection gateway. No acknowledgement yet: `sent` is the
  gateway receipt.
- `src/domain/documentation.rs`: the build-time SDK catalog (per entity a
  `@routing` description, an `@agent` guide and an index; a reference per
  symbol). Jev ranks entities on their descriptions against the latest and
  previous user message (`cognition::domain::RoutingRequest`), in parallel calls of 32
  (`cognition::domain::decide_in_batches`; a late or failed call loses only
  its own entities), for the per-turn prompt (≥ 0.5, top four, 48 KiB) or a
  `DescribeCodeTools` `task` (every relevant entity, 32 KiB); `ReadCodeDocs`
  reads symbol references (32 KiB). `Guidance::Selected` (owners with
  `auto-skills`) loads each entity's guide with its index; otherwise prompts
  carry `inline_guides`. The routines guide carries the Compose Routines system
  skill after it (`attached_skill`): code mode its code form
  (`compose_routines::CODE`), inline, routed or in a `DescribeCodeTools`
  result; direct hosts inline its routine-tools form
  (`compose_routines::DIRECT`). No byte budget counts the skill, so it never
  takes another entity's place. `mcp_guides` and `entity_guide` (no attached skill) serve
  hosts that carry areas whole. All of it is generated from the SDK; edit the TSDoc.
- The code-mode kind (`CodeModeKind`: `TypeScript` or `Dialect`) is the one
  value every agent-facing code-mode surface follows. `CodeModeKinds`
  resolves it once per turn (`CodeModeService`, cached by session and active
  turn in `domain/kinds.rs`): `Dialect` when the owner has
  `enable-agent-permissions` (the harness's `JsToolsRollout`) and the harness
  gates JS tools programs (`CodeModeService::with_js_tools`, wired wherever
  Deno runs programs). The in-process agent reads it at turn start
  (`TurnRequest::code_mode_kind`), the internal MCP for `tools/list`, tool
  calls (`CodeModeToolContext::kind`, `session_toolset(kind)`) and
  `ShowPermissions`; nothing else reads the flag. `execute` refuses a program
  of the other kind before recording it (`refuse_other_kind`).
- JavaScript tools programs (`ProgramLanguage::JsTools`, `js_tools`) run in a
  `Dialect` turn, and only they do: its `ExecuteCode`
  (`ExecuteCodeWithJsTools`) has no `language`; `source` is always the
  dialect and the optional `module` is TypeScript with no network, SDK or
  token (`code_execution`'s README, "The module"), read with `get`/`call`.
  `execute` refuses a dialect program in a TypeScript turn and a TypeScript
  one (or a module) in a dialect turn before minting a credential. A dialect
  program skips the TypeScript check (the gate parses and analyzes it); its
  module is checked (`check_program`) before anyone is asked to approve it.
  Only `source` is analyzed and gated; the approver is shown both
  (`ExecutionCredentials::issue` takes the module). A record keeps its
  `language` (left out for JavaScript, so those records read as before),
  its `module` (left out when absent) and the interpreter and catalog's
  `sdkFingerprint` (`code_mode_assets::JS_TOOLS_FINGERPRINT`), all in the
  `agent_code_execution.record` JSON, so no migration. The public MCP's
  `UserExecuteCode` stays TypeScript only, and the harness withholds it from
  calls an agent session in a dialect turn makes.
- Dialect docs sit beside the TypeScript ones and never replace them. A
  dialect turn's `DescribeCodeTools`/`ReadCodeDocs` (in
  `toolset_with_js_tools`, from `src/inbound/toolset/dialect.rs`) serve the
  hand-written guides in `src/inbound/toolset/dialect/` (program,
  results, permissions, module, search, examples); `select_documentation`
  returns nothing for a dialect turn. Each kind's texts must never teach the
  other (`each_kind_teaches_only_its_own_code`), every `tools.*` call in them
  must be in the catalog, and every `js` example must pass the analyzer
  (`every_dialect_example_is_analyzed`, Deno).
- `src/inbound/toolset.rs`: `toolset()` for sessions, `toolset_with_js_tools()`
  for a dialect turn (`session_toolset(kind)` picks;
  `ExecuteCodeWithJsTools`'s description is `toolset/session/js_tools.md`,
  `js_tools_permissions.md` and the PresentView schema in dialect terms
  (`dialect_view_schema`), none of today's TypeScript texts;
  `each_kinds_execute_code_teaches_only_its_own_code` holds both kinds to
  it), `user_toolset()` for the public MCP. With JS
  tools off, the session tools, the prompt's code-mode sections and the
  discovery guides are pinned byte for byte by
  `toolset/test/without_js_tools.json` (`UPDATE_TOOLSET_SNAPSHOT=1` rewrites
  it; only for a change meant for everyone).
  Tool texts are composed: host-specific parts in `toolset/session/`
  and `toolset/user/`, guidance both share in `toolset/shared/`. Edit shared
  guidance once, there.
- Agent permissions: credential issue may answer `CodeModeError::NotRun`
  (the program was checked and not run). `run` records it as `failed` with
  `error` (the model's text) and, when its permissions stopped it,
  `permission` (`ExecutionPermission`: `blocked` or `declined`), on both the
  record and the receipt, and returns the receipt. Absent `permission`
  serializes as before. The `code_mode.execution` span's `permission` field
  says `off`, `admitted`, `blocked`, `declined` or `cannot_analyze`.

## Boundaries

Inbound adapters authenticate and delegate to domain services. Outbound adapters
implement persistence; the harness composition root wires native actions and
session presentation. Never replay an uncertain submitted action.

## Tool contracts

- `ContentSearch`, `NameSearch`, `ListEntities` and `ReadChat` are covered by the SDK's `search`, `workspace` and `chats` entities (`macro.search`, `macro.workspace`, `macro.chats`); the `search` entity carries the search guide. Keep their filters in step.

Reviews write `review.decided` and `review.settled` through the injected
transaction-aware notification writer in the same revision-checked transaction.
After every successful save, `ReviewActions::announce_update` logs a
`_macro/review_updated` frame (review id and revision, no draft content) in the
session, best effort, so open session views refetch instead of polling.
Reviews persist the immutable acting account. Only that account may edit or
submit.
ACP presentation uses the session owner's transcript capability, independently
of the account that later sends the email or creates the event. Cards require
direct user authentication; programs (`macro_authorization::is_program_run`:
agent or routine attribution, or the execution header) cannot edit, submit, or dismiss through the HTTP decision endpoint,
which refuses them before decoding the decision; `DecideReview` requires a real turn prompted by the
review's acting account. Every Submit, from the card or the chat, waits for
`ReviewActions::approvable` (default: always), the hook a kind uses to refuse
until it is ready, and is refused with `CodeModeError::NotApprovable` (400, shown on the card
like a draft problem, so its text speaks to the owner; `DecideReview` appends what the agent
should do: nothing was queued, never promise to start it later). A write its fence refuses after the submit puts the
item back to pending with the reason, never `unknown`, and settles the review
with the typed `refused` outcome: the review is open again, unchanged.
Dismissing a review calls `ReviewActions::released`, so an import review
lets go of the plan it held. Creating a
review first asks `ReviewActions::presentable` (default: always), so a review
that cannot be presented (an import whose plan failed) is refused and never
saved. A saved, unpresented review is presented again on every read, unless
presenting it failed with `CodeModeError::Unpresentable`: it is then dismissed
with the reason and never presented. Creating it reports that error once;
reads and lists return the settled review. `GetReview`
reads final
drafts and outcomes. Legacy notificationId/notificationAttemptAt fields are no
longer delivery state.

## Checks

- `cargo test -p agent_code_mode --lib` from the repository root, with live local
  database configuration and `SQLX_OFFLINE` unset.
- Keep `toolset/session/js_tools.md`'s example (a program and its module)
  running: it runs end to end through the gate
  (`toolset/test/js_tools.rs`, `-- --include-ignored` with Deno 2.9.6 on
  `PATH`), its module type-checks
  (`the_descriptions_module_example_type_checks`), and its operations must be
  in the JS tools catalog (`the_js_tools_texts_call_catalog_operations`).
- The review toolset test builds every review tool through shared provider schema
  validation.
- The SDK catalog and operation labels come from `crates/code_mode_assets`,
  generated from the public SDK at build time; change the SDK or
  `packages/code-mode-sdk`, never a generated file.

Import reviews contain exactly one draft, with source `notion`, `linear`,
`jira`, `hubspot`, `asana`, `clickup` or `google_drive`. Source selection stays on that
draft through presentation and approval.
The optional `copySkipped` list records skipped Notion pages the owner chose
to copy. The import service applies it to the approved plan. Roll out the
server that decodes `copySkipped` before serving a web build that writes it.
Drain reviews with saved overrides before rolling back to an older decoder.

The web and SDK review types are generated from these Rust types with specta
(`src/bin/export_review_types.rs`, `just gen-agent-review-types` in `apps/web`).
Regenerate after changing a review type or a type a draft or result reuses; CI
fails on stale output.

- Create fresh invocation attribution in the credential issuer; managed MCP session provenance comes only from verified request context.
