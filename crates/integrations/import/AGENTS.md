# import

## What it is

Belongs to AI chat and Settings: the import pipeline tracking external items
(Linear, Jira, Asana and ClickUp issues, Notion pages, HubSpot CRM records,
Slack channels) as they're discovered,
accepted, and copied into Macro entities. Host-agnostic — chat tools,
Settings → Slack discovery, and the Slack archive import drive the same
primitives, distinguished only by the `initiator` recorded on each row.

Not to be confused with `crates/entities/foreign_entity`: foreign entities stay live in
the external system; an `ImportEntity` here is a ledger row for an item being
copied in, moving `staged` → `importing` → `imported` (or `discarded`). Rows
carry their source `kind`, an optional `parent_id` (the row they were imported
under), and an optional `review_id`; a team keeps one `importing`/`imported`
row per Notion or Linear object (`import_entity_team_object_key`), with
separate equivalent Jira, HubSpot, Asana and ClickUp indexes.

Notion workspace imports go through a reviewed plan: `ImportFromNotion`
(`plan`) reads the workspace over Notion's REST API (`import_notion`, through
the user's Notion connection when it gives API access), asks the decision model what to do with each page
and data source (copy, tasks, skip, or by hand), and stages the plan as ledger
rows. The agent presents it with `PresentReview` (kind `import`). A ready plan
ends with "Should I kick it off?"; the owner approves on the card or by saying
yes, which has the agent submit it with `DecideReview`. A plan still being made
gets no such offer: a yes before it is ready approves nothing (`DecideReview`
refuses), and the `import.planned` system turn that announces it cannot
approve, so the agent tells the user to approve it on the card once it is
ready and says so again when `import.planned` arrives. `plan` returns after a short wait
(`PLAN_WAIT`), usually while the run is still `running`, and the agent
presents the review at once: the harness ties the staged rows and the
`running` run (`import_run.review_id`) to the review, so rows staged later
take it too. Only a `running` or `ready` run takes a review: the harness checks
the report before saving one, and `attach_review` refuses a run that is
failed, being written, finished, cancelled or missing
(`ImportError::RunNotReviewable`, a typed `UnreviewableRun` carrying the kind, never the raw error), so a failed plan never shows as an empty
review. The first review presenting a plan, while it is planned or once it is
ready, holds it (`import_run.review_id`); any other is refused
(`PresentedElsewhere`) until the holder is dismissed (`release_review` frees
the run and its staged rows). Writing starts only through
`start_reviewed_write`: one statement moves the run from `ready` to
`importing` while that review holds it (or, for plans presented before the
run recorded reviews, its staged rows do). It records the review it admitted
(`import_run.write_review_id`, cleared when a new plan starts), so a write
that failed may be started again from `failed` by that same review once the
earlier writer's lease has expired, with its adoptions reset; any other
review of a failed run must replan. Otherwise it refuses typed
(`StillPlanning`, `PresentedElsewhere`, `NothingLeft`, failed, finished)
before anything about the plan changes, and returns the status it started
from; the owner's sharing choices are written only once it has started. A
failure before the write is held (or after `reopen_plan` put it back to that
status) is `ImportError::NotStarted`, safe to
approve again; once the write is spawned, the returned report is read
without failing the call. `SETTLED` only
says which runs a new plan may replace. A failed plan or write records its
`RunErrorKind` (`import_run.error_kind`, from `failure_kind`; `Interrupted`
when a run is given up on); the report and runs carry it, and the agent's
messages (`explain_failure`, `UnreviewableRun::describe`) and the web
copy are written from the kind. For workspace imports (Notion, Linear, Jira,
Asana, ClickUp and HubSpot runs and their rows), a run's and a row's error text is `failure_text`
(a sentence from the kind) and the import settlement carries `error_kind`;
their raw error is only logged, and the report never serializes `error`. The
single-page `ImportNotionPage` path still carries raw text (bead mac-il0j);
tracker errors keep a status and a typed reason, never the provider's text.
A tracker inventory's warnings are kept on the run (`import_run.plan_warnings`,
cleared when a plan starts and set once it is read), read with the run in one
query and put ahead of the rows' warnings, which stay as built. The report's
review is the one the run records, in every status, so a plan with no rows, or
one whose rows an earlier import holds, still reports as its review with its
warnings; rows name the review only for runs that recorded none. During a
rolling deploy a plan started by an older binary does not clear the column, so
it can show the previous plan's tracker warnings until the next plan. A stored kind this build does not know reads as `Internal`.
The imports tray lists a failed run until it is dismissed or a week has
passed since it last changed, and one that finished with failures (it needs
action) until it is dismissed; `/import/state` itself lists every run.
Planning stages the whole tree as soon as the inventory is read,
each row without a `decision` yet, then writes each decision-model batch's
verdicts onto its rows as it lands (`update_plan_rows`); the report counts
undecided rows as `deciding`, and the write cannot start until the run is
`ready`. A resumed plan stages the tree again, which is idempotent. On
approval the harness starts the write:
folders mirroring the page tree, documents, databases with rows, row bodies and
relations, and task lists as Macro tasks. Each page, row body and task is
created with its Notion page's created and last-edited times (`SourceDates`),
and folders are created dated by what is written into them
(`ProjectService::create_project_dated_by_contents`), so an import of old
pages stays out of Home, which lists documents and folders by `updatedAt`.
The Notion run row tracks it
(`running` → `ready` → `importing` → `completed`/`failed`/`dismissed`).

Every plan carries the user's `sharing` (`team`, `personal`, or `ai`, where
the decision model also answers `shared` per object), stored on the run so an
adopted plan keeps it. A user on a team must choose it
(`ImportError::NotionSharingRequired` tells the agent to ask); a user without
one plans `personal` without being asked, and the report's `onTeam` says
which. A failed plan's tool answer (`failure_reason` and `FAILED_NEXT` in
`core/src/toolset.rs`) explains the run's `error_kind` and tells the agent to
say it once and not plan again until asked, since a replan fails the same way. Each
plan item records `shared`, `sharedReason` and `shareable`
(`notion_workspace/sharing.rs`). The owner can flip items on the review card;
the draft's `shared`/`personal` lists are written onto the rows before the
write starts. Users without a team keep everything personal. Personal pages,
row bodies and tasks cross `WorkspaceWriter` with `ImportVisibility::Personal`
and are created with link sharing explicitly off, even when the owner team
defaults to TEAM or PUBLIC. Shared verdicts keep the entity/team defaults. New
root and mixed-content folders also start with link sharing off; folders that
contain only shared content retain defaults. Existing entities are not changed.
Convert reviewed sharing once with `ImportVisibility::from_shared`; derive team
and link policy from that verdict instead of passing independent flags. Keep
Shared link defaults when the user has left the team since review; team claims
only control explicit team grants.

Resolve each personal destination through
`ImportServiceImpl::personal_item_folder(user, import_id, destination, path)`.
`WorkspaceWriter::folder_has_explicit_grant` reads the folder and its ancestors
through Projects; links alone do not grant descendant access. An unsafe
folder is mirrored by `personal_mirror_folder(user, path)` under the lazily
created, top-level "Notion (personal)" folder, with Personal subfolders. These
public domain helpers also serve database filing. `notion_workspace/personal.rs`
owns the contract. The root and path identities live on `import_run`
(`personal_root_folder_id`, `personal_folder_ids`), survive subsequent runs,
and are checked for liveness and new grants before reuse. Relocations are
recorded in the item's metadata and listed in the report's warnings. Old shared
folders are never changed.
The write shares documents, databases (with their row bodies' folder) and
task-list folders it makes (`WorkspaceWriter::share_with_team`), and a page's
new shared folder branch only when everything written inside it is shared, since explicitly
sharing a folder grants access to its contents. A teammate's shared database is linked like a page, but relations
from this import's other databases into it are not linked.

## Start here

- `core/src/models.rs`: `ImportEntity` and its state machine — read the
  module doc comment for the staged/importing/imported/discarded distinction.
- `core/src/service.rs` + `core/src/service/admission.rs`: Slack
  discovery, staging, and acceptance logic.
- `outbound/src/mcp_slack_source.rs`: Slack discovery via MCP tool calls, with
  `fixtures/*.json` backing its tests. It and the single-page Notion import
  load one app's tools with `service::source_tools`: the handle the
  `connectors` `McpConnectionsService` gives for `ImportSource::connector`,
  never a slug or server URL of its own. Tests use `connectors`'
  `FakeConnectors`.
- `core/src/service/workspace.rs` (+ `run`, `events`, `scan`): shared source-scoped
  leases, adoption, reviews, notifications and the `Importer` plan/write contract.
- `core/src/service/tracker_workspace.rs` (+ `plan`, `values`): Linear/Jira/Asana/ClickUp
  group decisions, frozen source snapshots, task/project writes and relationships.
- `core/src/service/notion_workspace.rs` (+ `plan`, `triage`, `sharing`,
  `object`, `databases`, `links`, `reserve`, `start`, `dependency_review`, `write`, `values`, `report`): the Notion workspace import —
  planning, the decision model, who sees what, writing one object (claim,
  link or write), cancel and the report. Database columns and cells come
  from `import_notion_core::macro_cells`.
- `core/src/toolset.rs`: the AI-chat-facing import tools, in the core because the service drives them in its own agent sessions
  (`toolset/import_from_notion.rs` is the workspace import tool).
- `inbound/src/axum_router.rs`: the `/import/*` routes (state, accept/decline,
  Slack discovery, the Notion import report and cancel).
  `axum_router/ledger.rs` serves the ledger tools' operations to the SDK's
  `macro.imports`: `GET|POST /import/entities` (list, stage or record),
  `DELETE /import/entities/{id}` (decline) and `POST /import/notion/pages`
  (one page), with typed outcomes in place of the tools' prose.
  Recording an entity as imported (`record_imported`, shared by
  `CreateImportEntity` and this route) needs the caller to view it
  (`EntityCreator::can_view`, the entity-access view receipt; else
  `EntityNotAccessible`, 403), and never overwrites a row a running import
  holds (`importing`; `ImportRunning`, 409).

## Scope

- Owns: the import ledger, Slack discovery, admission logic, and the AI-chat
  and HTTP entry points into it.
- Not here: live references to external items that never get copied in →
  `crates/entities/foreign_entity`.

## Boundaries

- Depends on: `agent_session` (system events for the session presenting a
  review), `ai_toolset`, `ai_usage`, `ai_billing`, `connection_gateway_client`,
  `connectors`, `properties`, `import_notion` (Notion REST), `import_tracker` (tracker snapshots), `databases_types`
  (database ops the workspace import writes).
- Used by: `agent_tools`, `slack_integration`, `services/agent_harness_service`
  (cognition `/import/*` routes, the Notion sweeper, import reviews).

## Recipes

- Add an import source: `outbound/src/<source>.rs` (implement the source port)
  → `outbound/src/source_binding.rs` → `core/src/service.rs`.
- Add a toolset action: `core/src/toolset.rs` → `core/src/service.rs`.
- Add a route: `inbound/src/axum_router.rs` → `core/src/service.rs`.

## Checks

- `cargo test -p import_core -p import_inbound -p import_outbound` (`SQLX_OFFLINE` unset).
- `outbound/tests/source_tools.rs` covers tool selection with the connectors service.

## Gotchas

- An imported date property that is a bare `YYYY-MM-DD` is stored at 00:00
  UTC of that day for an importer with `enable-whole-day-dates`
  (`DocumentPropertiesApplicator::with_whole_day_dates`). Any other text, or
  without the flag, is read by `dateparser`, which gives a bare date the time
  of the import.
- Workspace imports write through the host's `WorkspaceWriter` (the
  `agent_tools` entity creator), which also implements `EntityCreator`; the
  import service's `N` type parameter is the Notion connection factory, and
  hosts that never call `.with_notion_connections` report Notion as not
  connected.
- Send Notion bodies to lexical-service (`POST /snapshot/notion`) for
  conversion with user and database-card mappings. Keep original hyperlinks in
  the initial workspace write. Once the reviewed writes finish, resolve exact
  page, database and view references against live, imported ledger destinations
  in the same personal or team audience. Verify ownership for a personal
  target because an adopted ledger row can point to a teammate’s copy. This
  handles earlier imports and forward or cyclic links. Apply only hyperlink changes to page and database-row
  bodies with `LinkBodyRevision` receipts for that review and a matching sync
  revision. Keep the original link for an unresolved target or a changed body.
  Rust keeps the `check_notion_markdown` tool-wrapper and database-only guards.
- Planning and writing run detached on the host's `TaskTracker`
  (`with_job_shutdown`) and survive their process (`workspace/run.rs`):
  the running process holds a lease on the run row (`lease_owner`,
  `lease_expires_at`, renewed by the heartbeat, recording the job: `scope` or
  `review_id`). Every take and adoption also sets a new `attempt_id`, carried
  on the job's `RunLease` (`take_run`, `AdoptedRun::lease`); an admitted
  retry clears it. A cancel from any process dismisses the run and settles its
  write in the same transaction (below); on
  shutdown the job stops at its next checkpoint and releases the lease. A run
  whose lease lapsed is adopted (`FOR UPDATE SKIP LOCKED`) by the next report
  read for that user or by the harness's sweeper (`agent_harness_service::cognition`): planning
  restarts, writing continues with the rows still `importing`. After five
  adoptions the run fails. A job's lease is a `RunLease`: the owner, the
  run's `adoptions` when the job took it, and for a write job its review
  (`review_id`; a planning job has none, since its run is presented while it
  plans). Every adoption bumps that count, and a new plan resets it and
  replaces the review, so renewing, releasing, the write's settlement and its
  fenced ledger writes (CRM's, and every writer's row failure through
  `fail_row`) match all three: a job whose run its own process adopted again,
  or whose review was cancelled and replaced, loses the lease (`LeaseLost`)
  and hands over. Stale-run and stale-row reapers skip Notion
  workspace imports for this reason.
- Resumed documents, row bodies and tasks use UUIDv5 ids from their ledger
  generation. Databases, starter tables, title columns and saved views also
  use deterministic ids, so replay after a lost create response reuses them.
  Database columns and options derive ids from their database; written markers
  record folders, inserted rows, the Page column and relation columns.
  Every import reuses the user's "Notion" folder (`import_run.root_folder_id`)
  while it exists outside trash; a deleted root is replaced on the next write.
  Remaining gaps: a crash between creating a folder or inserting a row batch
  and recording it can duplicate that folder or batch; a crash between applying
  a schema operation and recording it can fail that source on resume.
- Stage new plan rows with UUIDv7 ids and list tied creation timestamps by id
  ascending in SQL and after owner/team deduplication. A staging transaction
  shares one creation timestamp, so monotonic ids preserve sibling input order
  through writing and completion. Preserve existing ids: legacy random-id ties
  become stable without reconstructing their original order. Keep the ledger
  list inside its local 15-second statement timeout.
- `team_id` on a Notion row means "the team's copy": only shared objects take
  it, at `claim_importing` (staged → importing) before anything is written, so
  `import_entity_team_object_key` makes a second teammate's claim fail. A
  personal copy never takes it, so teammates never see or link to it and
  import their own copy. Planning marks objects a teammate already imported
  and shared as `alreadyImported` (no decision-model call, not counted as
  copies); the write links them. `service/lifecycle.rs` checks finished targets
  through `ImportedTargetReader` during planning and immediately before linking.
  Reviewed Notion, Linear, Jira and ClickUp all use that policy, including tracker tasks
  and initiative project identities. `ImportedTarget` maps ledger types once.
  Inventory reads run with at most eight concurrent requests; generation
  renewals stay sequential so parent and child locks keep a stable order.
  Liveness is independent of viewer permissions: losing access alone never
  renews a still-active target's generation.
  Missing or trashed documents, folders and database entities get a fresh ledger
  generation and write ids on explicit re-import; the old trash copy stays
  untouched. Renewal clears that generation's written markers, team claim and
  obsolete plan link/rationale fields,
  preserves child rows, and never resets an `importing` row. Under the ledger
  row lock the domain rechecks physical liveness, preserving a target restored
  while that lock was pending. A later restore is a separate lifecycle action
  and may coexist with the explicitly requested new copy. Delete handlers
  do not release claims eagerly: liveness checks repair stale claims, including
  deletion between planning and writing. A replacement write uses its own
  generation's document id even if the link snapshot still names the old team
  copy, and clears the review's obsolete `alreadyImported` target. Page, task
  and database-body writes read the run's shared destinations immediately before
  creation, so later writes use a replacement's id while live team ids stay put.
  Read the live page-link map after awaiting body resolution, which can wait
  while another write publishes a replacement id.
  A missing linked data source requires a fresh plan instead of guessing between
  a database and tasks folder without its original task mapping. Transient
  read errors preserve claims. A finished object deleted during a resumed write
  is staged and reported individually; unrelated objects still finish. Its
  target is omitted from new links. Personal verdicts never acquire the team
  slot when replacing a deleted linked copy. At write time `claim_team_object` decides per
  shared object: hold the claim and write, link to a finished copy, take over a
  claim whose holder's run has no live lease, or wait. A waiting row is
  checked again after the rest is written, then parks with `waiting_on` the
  holder's row: `mark_imported` links waiters in a second statement (the
  waiter holds the holder's row `FOR SHARE`, so neither misses the other), and
  a holder going back to staged releases its waiters to staged. Waiting rows
  outlive their own run; `settle_importing` leaves them while the holder is
  still being written. Left open: a takeover racing the original holder's own
  resume can leave both copies.
- The agent session presenting a plan's review hears what becomes of it as
  system events (`workspace/events.rs`), each produced in the
  transaction that moves the run (`NotionRunRepo::transition_reviewed_run`,
  through `agent_session`'s `NotificationWriter`): `import.planned` once a
  plan presented while planning is `ready`, and `review.settled` with the
  final report (outcome, counts, failures, by-hand items, root folder) once
  its write ends however it ended; both carry the workspace (`source`:
  Notion, Linear or Jira, Notion when absent) so tracker counts read as
  projects and tasks, including a resumed write and a stalled
  one given up on. A cancel settles a write itself, whatever its job does
  or whether it started: `cancel_reviewed_run` dismisses the run, sends the
  review's rows still `importing` (parked ones too) back to staged as
  `Cancelled`, releases teammates' rows waiting on them
  (`TEAMMATE_STOPPED`, their users nudged) and produces `review.settled` as
  cancelled, in one transaction bounded like a fenced write and locking the
  run, then the waiters, then the review's rows. A cancel that finds them
  locked past the bound changes nothing and answers 503 "The import is busy;
  try cancelling again." (`CANCEL_BUSY`, also the tools' answer).
  `attach_review` records the
  session (`import_run.review_session_id`, returned on the run by
  `/import/state` so the web's import tray can open it); hosts that run Notion imports
  build the ledger with `agent_tools::build_import_repo`, which wires the
  writer.
- The inventory counts each data source's rows, and takes its sample titles,
  from the pages `/v1/search` already returned (every row is a page there);
  only a data source search showed no rows for (a root fetched by id, or an
  empty one) is queried. Plan rows carry the sample titles (`sampleTitles`)
  and a task list's `taskFields` for the review card.
- While planning, the inventory's counts go over a `watch` channel to the run
  row (`scanned_pages`/`scanned_data_sources`, at most every 2s and once at the
  end, `workspace/scan.rs`); `list_runs` and the report show them only
  while the run is `running`.

## Related

- Rules: `.agents/rules/rust/architecture.md`
- Skill: `cloud-storage-hexagonal-architecture`

Keep structural folder roles separate in `import_entity_written`: the ordinary
`folder` marker is personal/mixed, and `folder` with object `shared` is the
all-shared branch. Replace its pointer when a user removed the previous folder's
grant; never restore that grant or add one to the ordinary marker. Reuse a legacy
ordinary folder only while the actual owner's team already has a direct Edit
grant; never promote a mirror folder. Record a separate-folder report warning
when a new visibility branch must be created beside an existing one. The
per-user write lease excludes other processes, and weak per-user async
locks serialize parallel mirror resolutions within a process. Never hold a
process-wide lock across folder creation calls.

Treat a Shared re-review of an incomplete data source as consent to share that
source's existing database, task list and body folders, plus direct grants on
its recorded tasks and row bodies that may have been relocated into the personal
mirror. Do not share a mirror or parent that also holds unrelated personal items.
Personal task imports omit teammate assignees to prevent assignment grants;
persist a typed `WrittenKind::TaskNotice` payload per task. Aggregate notice
counts once per source in report warnings; do not rewrite growing source metadata.
Use a dedicated written kind and typed payload for notices, never document markers.
Older workers reject TaskNotice markers until upgraded; interrupted writes resume
on updated workers. Exclude TaskNotice from resumable-output retention checks;
renewing a deleted generation clears notices and generation-specific folder reports.
Read counts only for Personal items in the current review, reject malformed
payloads, and clear the source's notices after a successful Shared retry. Reapply only the omitted
assignee on marked Notion tasks with this source's omission notice during that retry; preserve contents and other
properties, and keep the source retryable if a roster lookup or assignee write fails.
Strip obsolete claim metadata without rewriting the current reviewed visibility. Preserve
writer-owned folder report fields when staging or updating plans. Keep verdict
updates behind the exact-key lookup fence and recheck the owner on the updated
tuple; stale statistics must not turn a small batch into a user-wide ledger scan.

## Issue tracker workspace imports

ClickUp Workspaces, Spaces, Folders and Lists are groups (`clickup_workspace`,
`clickup_space`, `clickup_folder`, `clickup_list`) and become Macro projects;
tasks and subtasks are `clickup_task`. A ClickUp status's type maps the task
status (`open` Not Started, `custom` In Progress, `done`/`closed` Completed).
Tracker tasks are created with their source `IssueDates` as `SourceDates` where
the reader has them (ClickUp does; Linear and Jira pass none yet).

Builds tolerate sources they do not know: `get`, `get_own_by_foreign_id` and
`list_runs` skip such rows and runs (`known_source`), and stale-row repair
(`fail_stale_importing`, `fail_stale_runs`) touches only the sources this
build manages (`managed_sources`). Builds from before ClickUp have neither:
they fail to list a ClickUp run and their reapers restage or fail ClickUp
rows. So turn a new source's rollout flag (`enable-clickup-import`,
`enable-asana-import`) on only
once the rollback baseline is a build that has both. Until the flag has ever
been on there are no rows of that source for an older build to trip on;
turning it off later does not remove rows already written.

`ImportFromLinear`, `ImportFromJira`, `ImportFromAsana` and `ImportFromClickup`
use the same reviewed lifecycle as Notion. Hosts register their read-only
`import_linear`/`import_jira`/`import_asana` connections with
`with_tracker_connections` and `import_clickup` with `with_clickup`.
`WorkspaceImporter` scopes every operation to the
selected source; `/import/workspaces/{source}` and its `/cancel` route back the
review card. The legacy Notion method and repository names remain for callers.

Plans retain complete issue/group snapshots. The decision model triages groups;
issues inherit copy/skip/hand and sharing. Issues become tasks through ordinary
markdown conversion, comments append to the body, labels become personal tags,
and group projects are initiatives. Project and Parent Task properties link only
targets available in Macro. Assignees match team emails. Source values without a
Macro property equivalent stay in the body.

Personal tracker tasks and projects use the same `ImportVisibility::Personal`
policy as Notion items; shared verdicts retain ordinary link defaults.
Tasks and projects use UUIDv5 identities derived from ledger rows. Tasks record a
written marker before relationship enrichment and defer explicit team sharing
until it succeeds; only then are they shared with the team and marked imported.
Failures remain staged and appear in the report; replanning preserves rows with
written markers, so retrying a partial write reuses its identity.
Teammate copies are linked without editing them; only the holder keeps `team_id`.
A selected parent/project that failed or is still waiting is reported for retry.
Optional task properties and tags follow the existing best-effort enrichment
contract; original source values remain in the task body.

Tracker and CRM approval (`approve_reviewed_write`) commits the review fence,
the owner's sharing choices, the exclusions and Skip rows (discarded) and the
rows to write (claimed, `importing`) in one transaction, before the write job
is saved. A process that stops before the commit changed nothing; after it, an
adopted write resumes from exactly the claimed rows. A partial approval an
older binary left (fence, then sharing and discards in separate statements)
claims nothing, so its adopted write writes nothing rather than guessing.

Jira ids include the cloud id. Epic groups have a separate identity from their
issue task. Asana gids are global and used as they are; Asana rows are
`asana_task` and `asana_project` (teams, workspaces and projects). An Asana
task's status category is `completed` or `incomplete`: only `completed`
completes it, and an open task's section maps like a status name, else Not
Started. Tracker imports never use the generic accept/finalize paths; those
paths reject workspace-plan rows so approval cannot be bypassed.

## Inline and linked Notion databases

- Scan standalone page bodies before triage with at most four concurrent reads.
  Reuse inventory's search row counts/titles; do not query source rows during
  dependency discovery. Check cancellation and publish scan counters inside the
  loops, and discard each markdown body after extracting its references. Permanent
  read failures become named warnings; transient errors abort retryably
  rather than freezing unavailable dependencies into the plan.
  `plan.dependencyOf` names the pages referencing an external source; readable
  external dependencies start unticked as Link. A saved draft first offers
  each dependency as excluded; removing its id explicitly opts in. Review-scoped
  `DependencyReviewed` / `DependencyIncluded` markers fail closed for missing,
  legacy or different-review consent, including adopted writes. Approval atomically
  replaces the current review’s inclusion facts under ordered source-row locks;
  re-saving and approving a changed selection revokes its earlier inclusions.
  Start and resume derive authority only from these facts. These markers
  are prerequisites, not resumable output. In-scope inline sources retain their
  default Copy suggestion. Unavailable dependencies are visible by-hand rows without sharing controls.
  `plan.inlineOn` includes referenced sources already in selected roots; suggest
  Copy for in-scope inline sources. Preserve approved Tasks or exclusion choices at
  write time and report their `notImported` occurrence fallbacks.
- Finish ancestor folder sharing, then reserve approved databases and saved
  views with at most four sources in flight before converting any body. Drain
  admitted reservations before returning a transient error; retry without
  converting run-wide outages into permanent fallback links. Source validation,
  missing destinations and explicit source permissions degrade only that source.
  Incomplete view lists, source conflicts and unclassified source errors spend
  durable consecutive-failure receipts, capped at three before a named link
  fallback. Reset ordinary budget receipts only on successful reservation. Persist the terminal
  link outcome before reporting it, and bypass reservation on later re-plans of
  that generation. Retain at most three ordinary source attempts, one bounded
  outage snapshot and one terminal receipt. Consent markers never retain a generation.
  Unknown failures say
  "An unexpected error stopped <title>" in the report. Trace only the safe
  `error_type` and source UUID, never error text or titles.
  Authentication, storage, folder-access failures and rate limits remain
  run-wide without spending a source budget. A Notion 5xx/timeout spends only
  when a fresh uncached, paced read of another successfully reserved source
  succeeds after the failed pass. Count that single health probe in its child
  span; cached earlier successes do not qualify. Without a healthy peer, record
  a bounded outage snapshot under the existing failure-receipt kind. Require
  three distinct review attempts spanning 24 hours, with each gap at most
  12 hours; a longer gap restarts the chain and any successful reservation
  resets it. Re-delivery of the same review advances neither count nor time.
  Use the injected clock and record count/age in the child span. A 429 never
  records an observation. Atomically compare-and-swap only that snapshot under
  its owned current-review parent lock; preserve ordinary/output facts and write
  an eligible snapshot with its terminal outcome in the same transaction.
  Folder creation/existence and other untyped Macro service errors are
  run-wide; only source-local errors spend the unexpected budget.
  Folder access is rechecked next run instead of leaving permanent
  links. Recheck persisted cancellation before bodies and preserve Dismissed
  at settlement, with a typed cancellation checkpoint.
  Every failed reservation names its source; a pending teammate copy fails the
  attempt with a named wait message and remains safe to retry. Label claim
  operation errors as team-object claim failures, never as database outages.
  Use the source UUID as identity within the user/team ledger; globally unique Notion source UUIDs never dedupe by title.
- File owner-only databases with their page when safe. Keep each database's
  reviewed sharing separate. Before filing a Personal source, use the shared
  `personal_item_folder` / `personal_mirror_folder` path: explicit grants on a
  folder or ancestor relocate it to the persistent owner-only `Notion (personal)`
  mirror, with a report note. Derive visibility from the reviewed verdict, never
  the team claim. A folder's link-only setting does not grant database access.
- A readable Notion page explicitly selected as an import root gets Copy even
  if triage suggests Skip. Preserve Hand and each descendant’s own verdict. A new scoped
  plan can stage a previously discarded root again. Respect the approved
  review’s explicit Copy overrides for skipped Notion pages when writing or
  resuming the plan.
- `databases::body_links` builds a separate occurrence map for each page or row;
  `?v` selects the saved view, otherwise the first container tab is assumed and
  reported. Excluded sources retain `notImported` links and do not create folders;
  retain skipped page ancestors for the folder layout of written children.
  Persisted review rows are the writer’s canonical plan: retain discarded data
  sources as Skip references so start and resume report them as not imported.
  Hand dependencies cannot be included in the write. Keep their decision and
  reason in the report and settlement even when approval discards their rows.
  Keep permanently unreadable
  tab slots in list order; a missing default never silently selects the next tab.
  Retain other readable tabs and propagate transient detail failures.
- Stream rows once, checking cancellation per page, to collect date-range
  property ids and union timeline usage. Skip that scan when SchemaPlan exists;
  resumed writes use its recorded shapes. Cache source/container/view metadata
  per attempt, seed inventory schemas, and invalidate source schemas before
  write-time drift detection. Do not cache transient failures. Then
  retain schemas/ids/views only until writing. Re-read rows under the normal
  write pacer and concurrency bound; report schema or date-shape drift and write
  the values fitting the reserved schema. Record API row counts per pass. Persist
  `SchemaPlan` and `DateRangeProperty` markers atomically before applying schema
  operations, and reuse them on resume instead of changing Date/DateRange shapes.
  `SchemaPlan` fingerprints sorted property ids and kinds only: on structural
  mismatch fail that source and report unresolved card fallbacks. Names and option
  metadata drift warn instead. `ColumnOption` facts preserve the reserved option
  ids and labels; match row values by option id when present, otherwise by name.
  Omit unmatched values with counted losses naming the column and matching
  method, warning that wholly unmatched options leave empty cells and may be
  hidden by views filtering that column. Do not rewrite saved filters on resume. Keep
  other sources and pages running; never rebuild columns or store full snapshots.
  An older interrupted database without planning facts stops with a typed warning
  asking the user to re-import it; do not guess live schema through a new port.
- Discover row-body references only when writing. Sources absent from the review
  remain named Notion links with typed reasons and counted report losses; never
  import an unreviewed dependency while writing. Page-level dependencies remain
  in the review. Span page scans and dependency metadata as separate phases.
  Approximate filters preserve a superset of source rows and visibly mark the
  saved view name. Reserve readable, unique view names before creation; never
  display a source UUID. A ready database with an unavailable selected view keeps
  a default-view card and reports the approximation. Record typed occurrence and
  option loss facts in the same ledger batch as their completed row/body/task.
  Flush counted, human-readable warnings at most twice per source attempt
  (reservation and after writing, including failures), before marking it imported.
  Store new view/property/drift/body/placement warnings as typed metadata; keep
  Text only for legacy reads. Decode warning entries independently in reports and
  shared-database mappings, preserving known entries and rendering a counted typed
  notice for unsupported entries without logging payloads. Deduplicate generic
  malformed-reference notices separately from source-scoped people counts.
  Render source/view/property titles at the report
  boundary. Diagnostic paths may locate property context but never classify
  settings or supply user-visible labels; use the translator’s ViewSetting enum. Use a short “ ≈” saved-view suffix for filter approximation.
  Save native tabs first in canonical container order, then the source's linked
  views. Record multi-tab first choices by containing page, container, and
  selected tab, with the placement title in the report. A sole tab needs no
  detail. Group typed report details and keep exact totals alongside bounded
  samples. Use plain sentences for typed Notion failures, and omit redundant
  completion summaries from reports with itemized failures. Count confirmed
  copies and rows from the caller's durable markers,
  including rows from unfinished sources in the partial totals. Teammate links
  and planning estimates do not contribute.
  Report unsupported property types, including buttons, in the plan and report.
  Persist unmapped people counts with their row markers; keep mapped assignments
  and merge cumulative counts on resume. Keep the text title column first and
  put the row-body Page reference immediately after it so relations stay named.
  Reports merge cumulative snapshots by maximum count across retries; settlement
  events carry the same warning lines. Keep formulas and rollups labelled snapshots.
- Database ids derive from the ledger row; view ids derive from database and
  source-view ids. Record their written markers and reuse an existing caller id
  after a lost create response. Reuse the privacy helpers and persisted mirror
  ids used by pages and tasks; do not create a second personal root or guard.
  Before inserting Personal rows, recheck the reserved database's actual folder
  and ancestors for explicit grants. Stop that source with a typed sharing-change
  warning if a grant appeared after reservation; do not relocate it implicitly.

The inline writer adds `view`, `view_name`, `loss`, `schema_plan`,
`schema_metadata`, `column_option`, `date_range_property`, `dependency_reviewed`,
`dependency_included` and `database_reservation_failure` written kinds.
The failure kind also stores validated typed outage/terminal payloads. Its at
most five facts retain their generation; clear them atomically on success.
Serialize success reset with outage replacement under the same owned parent-row
lock, then delete using a fresh transaction statement snapshot.
A terminal outcome stays a link until a new generation replaces it. Retrying a
degraded source has no card action/API yet; report the link outcome without
promising a retry control. Partial-run summaries direct users to the report,
without telling them to retry terminal outcomes. Unknown future kinds stay
readable as
`Unsupported` prerequisites and stop only the affected source with a typed
report warning. Deploy compatible readers before writers; drain affected import
runs or keep compatible readers before rolling back to an older binary. Renewal
clears generation-specific fidelity warnings as well as markers. Bound display
labels in durable loss facts to 512 UTF-8 bytes before serializing marker keys.

Keep `NotionPlanRepo::dependency_ids`' literal Notion/data_source/staged/non-null
review predicates aligned with `import_entity_notion_review_sources_idx`.
Reconcile only the exact owned review; never scan an owner's import history for
review defaults on each edit.

## CRM imports (HubSpot, Attio)

`ImportFromHubspot` and `ImportFromAttio` use the same reviewed lifecycle with
no decision model. Each source reads its own inventory and converts it into
the neutral `CrmInventory` (`hubspot_workspace/plan.rs`,
`attio_workspace/plan.rs`: ledger keys, record URLs, source-only losses);
planning, writing and the report are shared in
`core/src/service/crm_workspace.rs` + `plan`, parameterized by the source's
`CrmKinds`. The host registers an
`import_hubspot_core::HubspotConnections` reader with `with_hubspot`, an
`import_attio_core::AttioConnections` reader with `with_attio`, and the
one `CrmImportWriter` (`ai_tools::CrmRecordWriter`,
over `crm_core::record_import`) with `with_crm_writer`; hosts without them
answer "not available".
Both are read through the connectors' API connection (Pipedream's app) and
the source's documented REST API (`import_attio` reads Attio REST v2); its
report section is `attio`, HubSpot's `hubspot`, both a `CrmReport`. A deal stage of Attio's is Won when its title is "Won" or "Closed
won", Lost when it is "Lost" or "Closed lost" (any case, symbols ignored),
else Open; Attio's confetti never decides it. A review warning names an open
stage with confetti, and a custom-titled open stage holding deals (Attio's
default "Lead" and "In Progress" stay quiet), since its deals may be terminal
in the team's workflow. The Attio import waits on its rollout flag, `enable-attio-import`
(`ImportSource::rollout_flag`, see below), off until it has been proved
against a real Attio workspace. A plan needs a team
whose CRM the user may use (`ImportError::CrmAccessRequired`) and a source
connection (`HubspotError::NotConnected`, `AttioError::NotConnected`, which
the tool turns into a connect prompt), both checked before the run starts, so neither leaves a failed import; every row is shared with the team and not shareable, so the card
offers no sharing choice. Rows are keyed so re-runs and teammates dedupe
through the ledger and the source's team index:

- HubSpot: `{portal}:{type}:{id}` (pipeline ids are words, record ids
  numbers), index `import_entity_hubspot_team_object_key`.
- Attio: `{workspace_id}:{object}:{record_id}` (objects `companies`, `people`,
  `deals`), and `{workspace_id}:pipeline:deals` for the one "Attio deals"
  pipeline; index `import_entity_attio_team_object_key`.

Reads of runs and rows (`list`, `list_runs`, `get`) skip a source this build
does not know, so a newer binary's rows never fail an older one mid-rollout,
but only once a build with these tolerant readers is deployed: a build from
before them converts every run's source and fails `list_runs` on one it does
not know. So a new source's rollout flag (`enable-attio-import`,
`enable-clickup-import`) stays off until no build without the tolerant readers
is the rollback baseline, and rolling back to such a build after the new
source's rows exist breaks the run list for those users.

An Attio plan runs the reader's connection check (`StagingCheck`) as the last
step before staging: after the team-copy and owner-ledger lookups
(`lifecycle::prepare_replace`), just before the repository stages the rows. A
connection turned off or switched to another account since the read fails the
plan instead of staging the old workspace (HubSpot has no check yet).

A CRM import still being rolled out waits on the same per-source flag gate
as the trackers (see "Issue tracker workspace imports"): `check_crm_access`
and `plan_crm` refuse with `ImportError::NotRolledOut(source)` before reading
the source, so a run adopted after its flag went off reads nothing, and
`write_crm` refuses before writing, so an approved, resumed, adopted or newly
scheduled write whose flag went off writes nothing (HubSpot has no flag). The CRM
tools answer it with `not_rolled_out_message`, calm and without a retry. The
same key gates the web catalog row (`ImportProvider.flag`, or `ledgerFlag`
for a row that stays an agent-led import while the flag is off, as Asana
does); the connectors listing's `importAvailable` does not read rollout
flags.

Plans are fully decided when staged: deals with no company or no live pipeline
are `skip` with a reason; everything Macro CRM cannot hold is a typed
`CrmLoss` on the row (its serialized names are stored: never rename one),
counted into the report's source section with the
owner match summary kept on the first row (`hubspotSummary`, not `summary`,
which the shared report reads as text). Writes go pipelines, companies,
contacts, deals. Each object is claimed for the team, then reuses a
`WrittenKind::CrmRecord` marker from a stopped write, then what CRM's
receipt says its request made (`CrmImportWriter::requested` for companies,
contacts and deals; a pipeline's create returns its own replay), then a natural key
(company domain, the contact's primary address, the deal's source URL in
the `Source link` of its company's entries in that pipeline, read once per
company and pipeline per write), and only then creates. A deal's source URL
is compared whole, query included, and an opaque key verbatim; only a HubSpot
import treats an HTTPS record page (`/contacts/{portal}/record/{type}/{id}`,
default port, no query) on any HubSpot app host (`app.hubspot.com`,
`app-<region>.hubspot.com`) as the same deal by its path, since that host
follows the portal's region (`CrmKinds::deal_link`). Stage labels are shortened to fit a select option, suffix included,
and told apart without case. A company or pipeline this write parked on a
teammate's write is not supplied by that write: the teammate's held finish
sends it back to staged with `TEAMMATE_IMPORTED` and nudges its owner, so
its contacts and deals fail as not yet imported and retry, with it, on a
fresh plan. A shutdown leaves the
object it cut short importing for the adopting process, and only a row the
write marked imported becomes a link target.
A contact or deal whose company is not imported yet fails and retries;
only a company the owner left out leaves its contacts without one
(`ContactWithoutCompany`, counted for this review only). The plan counts
every selected contact of a left-out company; once written, a contact whose
create failed is a failure instead, and one imported without its own
`CrmRecord` marker (matched to an existing contact or linked to a teammate's,
which keeps its company) is withdrawn. A contact still parked on a teammate's
claim is still counted (a known overcount). Every CRM create (pipeline,
company, contact, deal entry) carries a `CrmCreateRequest`: the team and
`UUIDv5(team, "<source>:<ledger key>")` (pinned in `core/src/ports/test.rs`;
changing the source spelling, key format or derivation strands every receipt).
`write_crm_object` (span `import.crm.write_object`, with `request_id` and
`outcome`: created, replayed, resumed, matched, journaled, linked, waiting,
fenced_out, unavailable or failed, carried from CRM through `CrmCreated`; a failure
records only its kind) asks CRM what the request made
before any natural key, so a record the request made is found again even
after a merge, a rename or a moved address; an unfinished contact is finished
by its id, without resolving its company; a record deleted in Macro (or no
longer visible) fails the object (`CrmRecordUnavailable`) and is never made
again. Every plan row records the CRM team it was staged for
(`CrmMeta::team`), and the write is bound to it: a user whose current team
differs when the write starts has every object refused with
`ImportError::CrmTeamChanged` before anything is claimed or asked of CRM;
requests, natural-key lookups (`company_by_domain`, `contact_by_email`,
which CRM answers only while that team is still the user's, else
`CrmMatch::TeamChanged`) and `resolve` all name that team. A row an older
build staged names no team and is written for the user's team at write
start.
A held object's `CrmRecord` marker and its finish go through
`record_held_written` and `mark_held_imported` with a `HeldClaim` (the team and
the job's `RunLease`): each first share-locks the run row and checks there
that the run is still `importing` under that lease and not past its expiry
by the clock, then locks the ledger row and checks the team claim, and never
restores the claim. Adoption skips a run row held that way, and renewal,
release, cancellation and settlement wait for it, so no lease change lands
between the check and the write. A write fenced out by a teammate's
takeover leaves the row importing (`fenced_out`) and files nothing; the
teammate's write replays the same request. A fenced write that finds its
lease gone (`HeldWrite::LeaseLost`, adopted or lapsed) stops the job as
`LeaseLost`: it hands over without cleanup or settlement, and its row
failures, linked finishes, cancellation cleanup and the run's settlement are
all fenced on the same lease (`fail_held`, `transition_reviewed_run` with
the lease), so a superseded job can change nothing of its successor's. A
cancel settles the write in its own transaction and drops the lease, so the
cancelled job's fenced writes miss and it stops without cleanup or
settlement.
CRM keeps the receipts forever (`crates/databases/crm/AGENTS.md`). A record recorded
without a request, a stopped write's `CrmRecord` marker or a teammate's
linked copy, is read through CRM (`CrmImportWriter::resolve`, the way a
receipt's replay reads it) before it is reused: a merged company or contact
files its survivor, and a trashed pipeline, a deleted record or one the user
can no longer see fails the object (`CrmRecordUnavailable`). It is never
written fresh, since a copy hidden from this user may still be live. Rows
parked on a teammate's write of the object (`Waiting`) are never linked by
that write: in the same transaction that finishes the object,
`mark_held_imported` locks them (waiters before the holder, the order a claim
takes) and sends them back to staged with `TEAMMATE_IMPORTED`, listed with
the failures. Planned again, the row links the teammate's copy through its
own write, which resolves it as its own user for the team its plan was
staged for. A
recorded deal whose pipeline this import could not take is resolved in the
team's copy of that pipeline, only a copy in the team its plan was staged
for, so a trashed pipeline reports its entry unavailable rather than not
yet imported. Finding no copy there while the user is no longer in that
team is `CrmTeamChanged`, not a missing pipeline.
`ImportedTarget` stays without CRM kinds, so `claim_team_object` never
renews a teammate's CRM copy.

## Google Drive imports

`ImportFromGoogleDrive` uses the same reviewed lifecycle with no decision
model (`core/src/service/drive_workspace.rs`, with `plan.rs`, `write.rs` and
`report.rs` beside it). The host registers an
`import_drive::domain::DriveConnections` reader and a `DriveImportWriter`
(`agent_tools::DriveDocumentWriter`) with `with_drive`; hosts without them answer
"not available". The import waits on its rollout flag
(`ImportSource::rollout_flag`, `enable-google-drive-import`), read through the
`ImportRollout` port the host sets with `with_import_rollout`
(`outbound::import_rollout::FlaggedImports`; `ImportsOff`, the default, keeps
every flagged import off). Planning and starting a write refuse with
`ImportError::NotRolledOut` before anything is read, and `plan_drive` and
`write_drive` check again, so a run adopted after the flag went off reads
nothing; the tool tells the agent it is not available yet. A plan needs a Google Drive connection with API access that downloads file
contents (`ApiHandle::downloads_bytes`; Macro Connect's does not, and the
connectors listing declares Drive `ImportSurface::DownloadApi`); anything
else is `DriveError::NotConnected`, which the tool turns into a connect
prompt, checked before the run starts. Imports are personal (`NotionSharing::Personal`,
`ImportVisibility::Personal`, no team claim and no team copies, so no team
object index); the card offers no sharing choice. A plan or write stopped by
Google's `dailyLimitExceeded` fails as `project_quota` (try tomorrow), apart
from `rate_limited`.

Rows are keyed by the Drive file id. The plan stages one synthetic root folder
row ("Google Drive", keyed by My Drive's root id), then the tree breadth first:
folders are `drive_folder`, Docs `drive_document` (exported to markdown,
embedded `data:` images dropped with a Markdown parser, so code and hosted
images stay; a non-UTF-8 export is a typed failure), Sheets and Slides
`drive_file` exported to xlsx/pptx, uploads `drive_file` byte for byte.
Names are cut to the destination's limit, `DriveImportWriter::name_limit`
(folders 100 graphemes, documents 200; Drive's name kept as `sourceTitle`).
Exports read up to `EXPORT_LIMIT` (10 MB, Google's export cap; longer is
`ExportTooLarge`), downloads up to `FILE_LIMIT`; an item trashed in Drive
after planning is a failed row ("moved to the trash in Google Drive") before
any byte is read. Files over `FILE_LIMIT` (50 MB) or without a listed size,
items whose owner turned off downloads (`canDownload`), shortcuts, other
Google types and file types `DriveImportWriter::file_type` refuses are `skip`
with a typed `DriveLoss`, counted into the report's `drive` section. Every
staged row carries the inventory's notices. The report's `bytes` sums uploads only;
`exports` counts the Sheets and Slides sized only when exported.

Writes walk the ledger's parent links (`parent_first`), folders, then
documents, then files: an item goes into its folder when that folder is in
Macro, at the top when the owner left it out, and waits for the next run
(failed, "Its folder could not be imported") when it failed in this write.
Filing is owner-only. A destination is shared when it or a folder above it
has a grant to anyone but the owner or a public or team link
(`DriveImportWriter::folder_is_shared`): a link viewer can post the folder
into a channel, and new contents inherit that channel's grant. A shared
destination is replaced by a private twin of the same name, kept on the
folder's row as the latest `private_twin:<generation>` written object and
reused while it is live and private (one per folder per write, checked
again before each reuse; a deleted twin, or one the owner shared or whose
link they turned on, gets a new generation, and a twin the guard refuses to
file goes in its parent's new twin). The
writer files under a scope that may not share (`NoSend`) and in
`agent_correlation::context::filing_privately`, so the filing guard
(`entity_access_db_utils::project_grants::refuse_filing`) refuses, in the
filing transaction, a destination granted or link-shared by then; it reads the
folder chain's share settings `FOR SHARE`, so a link turned on meanwhile waits
for the filing (`PrivateFilingRefused`; the item is then filed in a new twin).
Only Drive enters `filing_privately`; every other caller of the guard is
unchanged. Accepted window: inheriting grants runs in a second transaction
after the filing one, so a grant added to the destination between the two
still reaches the item. On a destination with no grants and no link (the
owner's folder or private twin) only the owner can see it, so only the owner
can add one: user grants come from access requests the owner reviews
(`access_requests::reviewers`), team shares need the owner
(`authorize_team_share`), posting a folder into a channel needs access to it
(`channels` reference sharing grants only with the sharer's access), and
moving the folder needs its owner too. That equals the owner sharing the
folder a moment after the import, which shares its contents by design.
Documents and files record a
`WrittenKind::Document` intent before they are created, which keeps their row
(and id) through the next plan, so a copy made whose row could not be marked
imported is settled later; a failure to mark it is
`ImportError::CopyNotRecorded`, whose row says the copy is in Macro. The
next run settles, without reading Drive, a Doc whose content is stored (in
place, while its folder still reaches only the owner) and a file the upload
finalizer made Ready (as it is). A Doc whose folder was shared since, a
file still Pending (its upload unconfirmed), or a copy whose content failed
for good (`failed`) is copied again as the next generation; only once that copy is published is the earlier one resolved as
a stale copy (a file trashed while it still matches its recorded
fingerprint, a Doc kept). Losing
the connection mid-write (401, missing scope, the connection removed or
needing reauthorization) stops it and fails the run as AccessLost
(reconnect), and Macro's daily quota running out stops it as `project_quota`
(try tomorrow), keeping that reason even when the row cannot be marked; item
permissions and export limits stay row-level. A trashed earlier copy waits
for the owner (restore or empty the trash). The plan's totals (outside My
Drive, already imported) are kept with the run (`import_run.plan_summary`),
written once the plan is staged and cleared when the next plan starts, so a
plan still listing, or one that failed before staging, shows none of an
earlier plan's. A Doc or file row's copy has generations: the first is
`Uuid::new_v5(ledger row, "drive-document")`, later ones
`Uuid::new_v5(ledger row, "drive-document:N")`, each recorded as a
`WrittenKind::Document` marker (object `generation:N`) before it is created.
That marker is the generation's reservation (`reserve_drive_copy`, fenced on
the attempt like a publish, run then ledger row): a generation reserved
before belongs to an earlier attempt that may still create it, so the write
takes the next generation and resolves the earlier one only after its own
publish (see the stale copies below). An adopter therefore never creates under an id a superseded writer
can still create; a superseded writer that already reserved may still
create its copy (see the stale copies below).
`DriveImportWriter::prepare_target` reads the latest generation, never
removes: a live, ready document the user owns is settled without reading
Drive; a markdown copy whose snapshot is stored but never published is
published in place while its folder reaches no one but the owner (one
shared since gets a new generation, filed owner-only, and the stored copy
stays unpublished; a share between that check and the publish is the same
accepted window as inheriting grants); a trashed copy is refused; nothing at all there is
written under that id; anything else (a pending copy, a pending file, a
copy whose content failed for good, a snapshot whose document was removed)
is written again as the next generation. Publishing
(`import_copies::publish_pending`) takes only a Pending (or legacy
Unknown) copy and clears its failure reason, so a copy that failed after
it was inspected is refused, keeps its reason, and is looked at again.

Copies are fenced on the write's attempt. The writer creates documents and
files Pending (`DocumentCreator::create_markdown_text_pending` /
`create_file_pending`: content stored, never marked Ready, and never cleaned
up on failure, so a failed create leaves its row for recovery). The write
runs as the attempt that took or adopted its run: `import_run.attempt_id`,
a new id set by `take_run`, `adopt_stalled_runs` and cleared by an admitted
retry (`fence_reviewed_write`), returned by the statement that sets it and
handed to the job (`write_plan`, `JobControl::attempt`), never re-read. And
`publish_drive_copy` makes the copy Ready and settles its row in one
transaction, locking the run row, then the ledger row, then the
`"Document"` row (the same order in every fenced statement; the document
statements are `documents::import_copies`, run in the import's
transaction), and only while
the run is still `importing` under that attempt, the row `importing`, and the
copy its latest `WrittenKind::Document` generation. Adoption takes runs
`FOR UPDATE SKIP LOCKED`, so it never takes a run under an in-flight publish,
and a publish after an adoption changes nothing. A binary copy's bytes go
under the document's ordinary versioned key, so the storage upload
finalizer may make it Ready before the import publishes it; the publish
accepts a copy that is already Ready (the fence is on the run and the
ledger row, not the document's state). A failed row is
marked by `fail_drive_row` in one transaction with the same run lock and
attempt check (`DriveRowFailure`); a failed check is an error, never a
fall-through to the update. A write that finds itself superseded (a publish
or failure mark that changed nothing because another attempt holds the run)
stops as handed over and changes no row. Only after its
own acknowledged publish are earlier generations resolved
(`remove_superseded_drive_copy`, under the same fence and the stale-copy
rules below). The import never deletes a document or anything stored
under a copy's id (no sync-service or storage call): a snapshot whose
document is gone is simply never reused, since no generation reuses an
earlier id. Stale copies: a writer superseded after reserving
can still create its copy, which is a document like any other, listed in
its folder, and Ready once the upload finalizer handles a binary. Each
generation's reservation records a fingerprint of what the copy is
created as (`CopyFingerprint`: its exact name, `DriveImportWriter::copy_name`,
folder and, for a file, the digest of the bytes it is created from,
`documents::import_copies::content_sha`; column
`import_entity_written.fingerprint`). A stale copy is
resolved (`StaleCopyOutcome`) only once its row is `imported` on a
different copy, a committed replacement (a successor that only reserved
is not one: the copy may be the only durable one), no row links it, and it
is an earlier generation of the row or a copy a renewal carried over. It
is never deleted: at most it is moved to its owner's trash
(`documents::import_copies::trash_copy`, the same writes as the owner's own
delete: `"deletedAt"`, the registry's deleted mark, pins and history), whole,
with its versions, annotations, comments and stored content, so the owner
can restore it and the trash's 30-day expiry (`deleted_item_poller` -> the
document delete worker) purges it, its storage objects and any sync
snapshot like any trashed document. No event is published for it (an
accepted follow-up: a system-trash notification): a view or list already
open shows it until it is reloaded, and no `document.deleted` webhook or
suggestion transition follows; fresh reads apply the trash rules. Only a file is trashed,
and only while `trash_copy` proves it as the import made it: under the
document's row lock (the lock `save_document` takes before adding a
version), same name and folder, not trashed, and its one version is the
recorded bytes (a binary may be Ready: the upload finalizer makes it so).
Edits that add no version (a PDF highlight, a comment, a Canvas session)
are not looked for: trashing keeps them and the owner can restore it. A
Doc is never trashed, Pending or not: its body lives in sync-service,
which can be edited while the row is Pending; an earlier generation's Doc
(a crash or an adoption mid-create) stays as a Pending duplicate. One the
owner renamed, moved, trashed or saved again, and every Doc, is theirs:
marked `stale_copy_kept` and never looked at again. A copy with no
fingerprint, or a file without a recorded digest, is never trashed.
Discovery does not depend on the review: `stale_drive_copies` reads the
owner's unresolved candidates, and a renewal
(`renew_deleted_target`, Drive only) carries the old generation's
unresolved copies over to the renewed row as `stale_copy` markers. They are
resolved by the writer's own check right after creating, the adopter's
cleanup after its publish, a sweep when every Drive write starts and when
it ends normally, and the stalled-import reaper (`sweep_round` ->
`sweep_stale_drive_copies`, every minute, for owners with no Drive write
running whose run is flagged `stale_sweep`: set when a copy is reserved or
carried over, cleared by `finish_stale_sweep` once no marker keeps a
fingerprint; a published copy's marker drops its fingerprint, and a
reserved copy never created stops being a candidate after an hour). A
write that stops on a fatal error skips its end sweep; the reaper resolves
what it left. Discovery returns only candidates a resolution decides, at
most `SWEEP_LIMIT` (200) per round: those reserved over an hour ago
first, then recent ones whose copy exists, scanning at most `STALE_PAGES`
pages of 200 (2,000) recent reservations. A late copy whose replacement is
settled is usually resolved in the next reaper round; it waits for a
later round when 200 earlier candidates fill the round, and for earlier
reservations to expire (an hour) when 2,000 recent never-created ones
precede it.
Bounded residual: a writer stalled for more than an hour
after reserving (its candidate expired meanwhile) that then creates its
copy and dies before its own check leaves that copy for good. Never a
loss: the linked copy and any copy not proven untouched stay visible, and
a trashed one stays restorable until the trash expires. Rollout: `stale_copy` / `stale_copy_kept` markers are new written
kinds; deploy readers before writers, as for `TaskNotice`. Markdown is created with an awaited snapshot write
(`DocumentToolContext::awaited_creator`), so a document is Ready only once
sync-service holds it. Word files and native spreadsheets are typed skips (they use other creation
lifecycles). Folders resume through a `WrittenKind::Folder` marker; a
crash between creating a folder and recording its marker still duplicates
that one folder. Approval goes through the shared tracker path
(`start_tracker_write` → `approve_reviewed_write`): the fence, the
exclusions and the claimed rows commit in one transaction, so a resumed
write always finds the rows its approval claimed. With the rollout flag off, every
`ImportFromGoogleDrive` answer says `available: false`: plan (and approval)
refuse before reading Drive and point the agent at the connector-based
import; status and cancel still answer for a run already there (cancel only
reduces work) and tell the agent not to plan or approve again. The tool is
still listed (per-user tool listing is a shared follow-up). Left open (shared with
every reviewed importer): folder rows and other importers' rows are not
fenced on the attempt, so a stale worker can still mark a folder row before
its write ends; Drive's Docs and files are fenced as above, and a folder can
be made twice.
A write's end is fenced on its `RunLease` for every importer (see the CRM
section), and an `importing` run's also on the lease's attempt, so a
superseded writer whose owner, epoch and review still match (a retry by the
same process after the adoption count was reset) leaves the run unchanged; a
`dismissed` one settles as the lease allows.
A Drive plan is fenced on the attempt of the lease it runs under
(`RunLease::attempt`): its start (`begin_plan_summary`), scan progress
(`record_scan`), renewals of deleted copies (`renew_deleted_copy`, which for
Drive locks the run row before the ledger row, the order staging takes),
staging (`replace_drive_plan`, also on its plan marker, under the run's row
lock) and totals (`set_inventory_summary`); a superseded plan changes none of
them and returns as handed over. Every plan's end (`end_plan`) is fenced on
its lease, as a write's is, so a planner another attempt took over never
moves the run or produces its event.
Resolved by the shared approval fix: claims are taken in the approval
transaction (`fence_reviewed_write`). Shared follow-ups: fence every
importer's row settlement on the attempt, and fence other importers' plans
by a plan-attempt id (stage writes and Ready/Failed settlement, as Drive's
staging and totals are: `begin_plan_summary` marks the run with the plan
attempt, and `replace_drive_plan` and `set_inventory_summary` write only
while the run is `running` and still marked by it). Failed rows record
Macro's own reason per failure kind, never Drive's text or a name. Drive runs
are swept with the other workspace sources when the host registered Drive.
