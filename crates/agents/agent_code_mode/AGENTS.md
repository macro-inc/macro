# Agent code mode

## Scope

Execution credentials carry the authenticated session bot for SDK message
attribution while using the explicitly selected `acting_as` account's API
permissions. Credential issuance resolves and approves that selection before
minting. ExecuteCode requires the originating prompt’s `turn_id`; admission and
credential approval must reject a replacement turn before adopting its account.
Saved execution retries must match both actor selection and original
turn, so a later requester cannot inherit an earlier execution result.

Owns session-authorized code executions, user-scoped executions for the public
MCP, SDK documentation selection, saved execution records, and durable review
stacks. Process isolation belongs to
`crates/agents/code_execution/core` (runner in `code_execution_outbound`); session presentation belongs to `crates/agents/agent_session`.

## Start here

- `SKILL.md`: the agent-facing TypeScript contract and examples. Every
  whole-program example here, in `inbound/src/toolset/guides/` and in SDK
  `@agent` guides and the compose-routines skill is fenced `typescript` and
  must type-check (`every_documented_example_type_checks`, which CI runs with
  the Deno tests). The suggestions brief's programs are checked by the
  harness's `suggestions_brief_programs_type_check`.
- `core/src/service.rs`: execution admission, identity and persistence; tool
  receipts include observed SDK activity for inline conversation snapshots.
  Session and user runs type-check the program (`check_program`) before
  credentials are issued, so a program with type errors never asks the owner
  for approval or gets a token.
  A session call names its module by `source` or by `revise`
  (`Program::Revision`): edits to the module an earlier execution of the same
  session saved, applied by `Revision::apply` (each `old_text` exactly once)
  before validation, so a fix sends only what changed. The record keeps the
  revised module as its source.
  A session program may return up to two SDK images (`images: [await
  canvas.render()]`); records keep only their static file ids, and every
  receipt (a saved retry too) loads their PNGs through the `ModelImages` port
  into a top-level `modelMedia`, which `agent::tool_media` turns into image
  blocks as it does for `RenderCanvas`. The harness adapter is
  `agent_harness_service/src/code_mode/images.rs`.
- `core/src/user.rs`: `UserCodeMode`, runs as an authenticated user with no
  session, journal or reviews; shares outcome validation with the session path.
- `core/src/reviews.rs`: review revisions, claims and outcomes. Normalize
  It takes `source` or `revise` like a session call: each run mints an
  `executionId` and keeps only its module, under the user, through the
  `UserPrograms` port (harness adapter
  `agent_harness_service/src/code_mode/user_programs.rs`, Redis, one day).
  Keeping it is best effort: the run goes ahead without it, and a revision
  of a module not kept (expired, or another user's) is refused.
  pending import dependency defaults before saves and refreshed reads; only
  successfully saved exclusions establish per-dependency review scope. Never
  infer inclusion from an older draft's missing exclusion id.
  `core/src/reviews/drafts.rs` holds the typed drafts and results: items
  keyed by kind, and the import plan selection. Email and calendar drafts
  and results (`drafts/email.rs`, `drafts/calendar.rs`) copy the wire shape,
  docs and names of the `SendEmail` and `CreateCalendarEvent` tool types,
  which stay in their inbound crates; AHS hands them to those tools as JSON
  and its review test asserts the JSON schemas match. Change both together. Decoding is the only validation
  (`decode`, location-only errors); value constraints are nutype newtypes.
  Submit refuses incomplete drafts (no recipients, no title, ends before it
  starts) before claiming the batch.
  `decide_for_session` (the `DecideReview` tool, `inbound/src/reviews.rs`) is the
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
- `core/src/reviews/views.rs`: a view is a review with nothing saved.
  `POST /agent-sessions/{id}/views` (`execution.views.present`) shares the
  review's authorization, decodes the view with `dynamic_ui::decode_view`,
  and streams it as a completed `PresentView` call (`view_<id>`) through
  `ReviewActions::present_view`. There is no `PresentView` tool: ExecuteCode's
  description carries the view schema and when to present one.
- `core/src/connected_apps.rs`: a running execution's connected apps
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
  a call egress's budget (`agent_egress_outbound::budgeted_mcp`) could not
  get through; it did not run.
- `core/src/teammate_apps.rs`: an agent teammate's own connected apps,
  outside any session. `GET|POST /teammates/me/connected-apps…`
  (`inbound/src/teammate_router.rs`) admits only a teammate's own account
  (`Teammates`, over `team_agents`) and calls through `agent_egress`'s
  `AccountMcpExchange` (harness adapter
  `agent_harness_service/src/code_mode/teammate_apps.rs`): nothing is held
  for approval, since a teammate spends only its own connections. Search is
  `connected_apps::search_across`, shared with executions. Failures answer
  an `ErrorResponse`.
- `core/src/ui_commands.rs`: a running execution's `macro.ui.open`.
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
- `core/src/documentation.rs`: the build-time SDK catalog (per entity a
  `@routing` description, an `@agent` guide and an index; a reference per
  symbol). Jev ranks entities on their descriptions against the latest and
  previous user message (`cognition_core::RoutingRequest`), in parallel calls of 32
  (`cognition_core::decide_in_batches`; a late or failed call loses only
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
- `inbound/src/toolset.rs`: `toolset()` for sessions, `user_toolset()` for the
  public MCP. Tool texts are composed: host-specific parts in `toolset/session/`
  and `toolset/user/`, guidance both share in `toolset/shared/`. Edit shared
  guidance once, there.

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

- `cargo test -p agent_code_mode_core -p agent_code_mode_inbound -p agent_code_mode_outbound` from the repository root, with live local
  database configuration and `SQLX_OFFLINE` unset.
- With the pinned Deno runtime on PATH, run
  `cargo test -p backend_integration_tests --test documented_examples -- --ignored` to
  check the documented code examples.
- The review toolset test builds every review tool through shared provider schema
  validation.
- The `entity_route_evaluation` integration target in `backend_integration_tests` measures routing against the real Jev
  (ignored; needs `TYPESAFE_API_KEY`). It uses the outbound Jev client.
- The SDK catalog and operation labels come from `crates/agents/code_mode_assets`,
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
(`core/src/bin/export_review_types.rs`, `just gen-agent-review-types` in `apps/web`).
Regenerate after changing a review type or a type a draft or result reuses; CI
fails on stale output.

- Create fresh invocation attribution in the credential issuer; managed MCP session provenance comes only from verified request context.
