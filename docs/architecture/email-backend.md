# Email backend architecture

The email backend separates HTTP and queue delivery from use-case policy and
infrastructure. The [frontend architecture](email.md) describes the view,
composer, and rendering boundaries.

## Ownership

| Layer | Location | Responsibility |
| --- | --- | --- |
| Inbound | [HTTP API](../../services/email_service/src/api.rs), [queue workers](../../services/email_service/src/pubsub/mod.rs), [email routes and tools](../../crates/email/email/inbound/src/lib.rs) | Extract identity and requests, decode messages, call a domain service, render errors, acknowledge or retain deliveries. |
| Domain | [email domain](../../crates/email/email/core/src/lib.rs) | Authorization and workflow decisions, retry/disposition policy, state transitions, and ports for effects. |
| Outbound | [service adapters](../../services/email_service/src/outbound.rs), [email adapters](../../crates/email/email/outbound/src/lib.rs) | Implement ports using PostgreSQL, provider APIs, Redis, queues, storage and notifications. |
| SQL access | [email_attachments](../../crates/email/email_attachments/AGENTS.md), [email_links](../../crates/email/email_links/AGENTS.md), [email_messages](../../crates/email/email_messages/AGENTS.md), [email_threads](../../crates/email/email_threads/AGENTS.md) | Statements, relational predicates and locks per table family, on a pool or the caller's transaction; connected inboxes, their history and Gmail history cursors sit behind `email_links` ports. |
| Composition | [API composition](../../services/email_service/src/composition/api.rs), [shared composition](../../services/email_service/src/composition.rs), [worker types](../../services/email_service/src/composition/workers.rs) | Build clients and adapters, then inject them into services. Worker-specific composition stays beside each worker in `worker::context`. |

HTTP handlers obtain identity or typed access receipts at the edge. The domain
checks use-case permissions; adapters execute the requested effects. The service
and database crates still contain legacy workflow helpers, listed below, so their
directory names alone do not establish that every boundary is complete.

## Contexts and startup

`ApiDependencies` supplies the API's raw clients to `api_context`. `ApiContext`
retains composed services, authentication/router states, configuration and the
internal API key. Correlation's database/JWT wiring and invitation repository
composition happen at startup. Some concrete generic service aliases remain in
`api/context.rs`; they describe composition and do not run queries.

Every queue-worker context contains its service and `sqs_worker` receive/ack
handle. There is no shared `PubSubContext`. `BackfillWorkerEffects` and
`InboxSyncEffects` each retain only their own outbound dependencies; the CRM
adapter, retry flag and notification feature flag have their own owners.

The scheduled worker builds `ScheduledDeliveryAdapter`, forwarded-attachment
support and `ScheduledDeliveryService` once in `scheduled::worker::context`.
Each delivery calls that service. Claims, message state and transaction lifetimes
remain per delivery; composing a service once does not hold a database transaction
open between messages.

Keep connection-opening calls in their startup order when changing wiring.
Preserve the listener's task boundaries, cancellation, trace adoption,
acknowledgement and visibility renewal. Backfill's visibility heartbeat remains
around its operation; link manager's visibility-renewal wrapper remains around
each delivery. Those are transport lifecycles, distinct from domain retry policy.

## IMAP integration

The [engine architecture](imap-engine.md) covers protocol, credential,
connection ownership and deployment boundaries.

IMAP uses the existing durable folder-stream, reconciliation, command, draft
and projection workflows. Protocol workers bind `PgMailboxSync` to one provider:
an Outlook gateway can never claim IMAP work. Projection uses one shared claimer
across providers and routes attachment reads through `ProviderAttachmentBytes`
using the current link provider. Gmail's legacy history ingestion stays separate.
IMAP skips OAuth token acquisition,
Graph watches, address-book streams and calendar grants. The in-process engine
hands committed change or credential-failure hints to
`ImapNotificationService` through `outbound/imap_notifier.rs`; the domain
ignores stale generations, wakes folder work, and records reconnect state once.
Periodic polling recovers lost hints.

The projection claim locks at most 64 due rows, then checks unfinished heads in
a fresh READ COMMITTED statement. Within a link it orders events by thread, or
by message when the event has no thread. Link-level event kinds have independent
order. An event in backoff therefore preserves order for its own entity while
other events, including reauthorization notices, can proceed. Within each
entity, order by `(seq NULLS FIRST, id)`; locked and delayed predecessors block.
Sequence allocation does not define the order of independent producer
commits. The draining NULL-sequence cohort has only v7 IDs, which do not order
different producers within a millisecond. This order holds only once every
projection worker runs this claim: during a rollout or rollback an older worker
ignores `seq` and `blocked_until` and can project a due successor while a newer
one waits on its predecessor (the per-row lease still prevents a double claim).
Treat per-entity FIFO as active after the old workers have drained. Keep local blocking in
`blocked_until` and real retry times in `available_at`. Finishes serialize
per link and wake one successor for their entity
in their transaction and again after commit to catch a concurrent insert. The
post-commit wake is best effort: its failure is logged while the committed
finish stays successful. An event this binary cannot decode keeps its place:
its successors for the entity wait behind it (see decode deferral below).
Wakes write only when clearing a deferral. New successor
deferrals use a two- to three-minute jittered backstop if a wake is missed.
A maintenance-only claim polls for more work immediately.
Inactive work parks outside the due index. Catalog, folder/live streams and
reconciliation use bounded 64-row due windows followed by a fresh-snapshot claim;
independent folders and messages have no per-mailbox FIFO floor. Exact indexed
eligibility includes the lease deadline, real due time and provider retry floor.
Claim maintenance relabels legacy stream and reconciliation routing to match
the link's provider. Sync claims take no fleet-wide advisory lock. Mutation
claims serialize per provider. Outlook also takes the legacy advisory lock
first so rolling binaries share the same serialization. Both take short
parent locks only before parking candidates.

Draft and command claims use provider-scoped indexed windows, never one probe
per link. Drafts inspect at most 32 native and 32 legacy NULL-provider keys;
commands use 32 native and 16 legacy keys to bound routing writes. Both limit keys
before skipping held rows. New writers derive routing from the parent; bounded claim
maintenance labels old NULL rows without a rollout backfill. Acquisition compares
the copied provider and generation with the current parent, so routing metadata
cannot authorize a different gateway. Exact finite CASE indexes include the real
due time, live lease and separate local blocker. Terminal and resting work stay
outside the due range; normal and uncertainty-recovery modes retain distinct
partial predicates for generic plans. A maintained window reports Progress; only
an empty window lets the worker sleep.
The per-draft schedule recheck first limits a lookup by (link_id, message_id),
then applies due/sent/processing eligibility outside that lookup. Time predicates
cannot select a global schedule range under misleading due-time statistics.

Mutation dependency checks run lazily over ordered locked IDs with a shared
budget of 128 reserved probes per claim; the first eligible row stops the walk.
Commands charge their target count, drafts charge their candidate scope's live
lease count; early EXISTS exits may execute fewer probes than reserved. One
loop bounds evaluation to two seconds, with a one-second database statement
limit. Each row's evaluation runs in a savepoint. Work this binary cannot
decode (a newer binary's payload, during a rollout or after a rollback) is
rolled back to that savepoint, so its lease, state, attempts and payload stay
as they were, and only `blocked_until` moves: 5 minutes, doubling per failure up
to an hour. `email_mailbox_work_decode_deferrals` counts it per work item and a
successful claim removes the row; projection events defer the same way and keep
their entity's successors waiting. The claim span records the backlog and its
oldest age (`mailbox.decode_*`, `projection.decode_*`), which the
`imap-mailbox-backlog` monitors read. Only a probe-budget, probe-accounting or
missing-disposition failure is terminal: it is marked within its claim
transaction, keeps its payload, and the quarantine records only its work
identity and a closed reason. Command overlay cleanup runs in the parked-work
worker, in separate bounded, retryable pages.
Commit is
awaited separately so the evaluation timer cannot report a committed lease
as an evaluation timeout; transport failures at commit can still be ambiguous. A 65-row count
prefix identifies wide old-format commands, an explicit exception to the probe
budget. They are evaluated alone, one page of 1,000 targets per claim in
primary-key order: a cleared page records `predecessor_cursor` and steps
aside for a second, a blocked one defers for 60 seconds, and the last page leases it.
Earlier pages stay cleared because a predecessor is accepted before the
command and can only finish. Orders and targets are never rewritten. A row
whose own check hits the statement limit is rolled back to its savepoint and
held for 30 seconds, so the rows behind it still run. Old
writers and the default-off or failed flag path can still create these commands;
this is a recurring cost until that enqueue path is retired, not a one-time
deployment drain.

Flagged new organization actions enqueue atomic chunks of at most 64 targets
with one action ID (the first command ID). Disjoint chunks need no consecutive
identity orders. The grouped receipt remains Pending until every chunk finishes,
then Cancelled (including unknown) before Failed, otherwise Applied, preserving
the single-command policy. An unrecognized terminal status fails decoding
instead of reading as success. A terminal chunk from an older generation still
contributes after reconnect. Email-service API and message-label writers share
one snapshot of the default-off `enable-mailbox-action-chunks` flag; GraphQL
polls the same `email-mailbox-actions` context. Agent-harness and ai_tools still write the legacy shape. Authorization remains
in the action service.

Overlapping-target command predecessors are found through a partial target index
on copied parent link, generation and accepted order where the parent is
unfinished. The database derives those index facts on insert and maintains them
on parent terminal/generation changes, including writes from rolling binaries;
nonterminal status transitions do not rewrite targets. The same transaction that
installs the triggers fills only the existing unfinished backlog. Terminal
receipts remain retained without backfilling their historical targets. Claims
and wakes recheck the authoritative parent by primary key. Draft exclusion starts
from a candidate draft's live-lease range by link, generation and expiry, capped
at the remaining budget plus one sentinel. Each inspected lease probes only the
(command_id, message_id) target key, independent of command width. A scope that
exceeds the remaining budget waits for the next claim's fresh budget. If even
128 probes cannot prove exclusion safe, a 60-second local deferral waits for
orphaned leases to expire; it never changes real retries or leases. The span
records overflow and the lease-count lower bound. Unleased commands can wait for
draft synchronization without blocking it. No runtime target repair or legacy-history scan is needed.

Drafts, autosaves and sends have no mailbox-wide FIFO. Their existing schedule
and per-draft lease rules remain; editing or rescheduling re-arms a resting
synced draft. Commands retain accepted-order FIFO only where unfinished commands
share a target in the same generation. Delayed, leased and confirming predecessors
still block, while terminal predecessors and unrelated targets do not. Parent
ineligibility parks work for the shared sweep. Local dependency deferrals expire
within 60 seconds, plus the ordinary worker poll and available database/service
capacity; they never replace a real retry or lease floor. Fenced completion wakes
bounded target successors only after commit, in key order with SKIP LOCKED. A failed best-effort
wake leaves the committed result successful and the local deadline as backstop.
A command with more than 64 targets can leave later targets to that backstop.
The temporary NULL lanes/indexes retire only after an authorized zero check and
old-writer review.

An IMAP reconnect rebinds unresolved message commands to the new generation.
The worker reads fresh provider flags, keywords and folder state before
applying any difference. A target already in the intended state only needs
confirmation. An unsettled move waits for the provider location to resolve.
Compose and organization projection preserve agent correlation in the
scheduled row and projection payload so delayed activity retains attribution.

The parked-work recovery sweep visits parked links rather than their backlogs,
using one next-link index probe per family and one shared cursor. Its 64-row
page shares quota among projection, streams, reconciliation, drafts and commands,
then borrows unused room once; this guarantees room for each family with at most
ten bounded updates.
New activation and recovery paths clear bounded pages immediately. If a
probe exceeds its statement limit, its savepoint rolls back and the next
attempt halves the link's row limit. A link that fails with a one-row quota
waits for the next sweep. The cursor commits after each link probe. The
two-second page deadline rolls back the outstanding probe only.
Old-binary link changes converge through the five-minute sweep.

The public IMAP API derives the mail address and owner from the authenticated
session. The service checks provider conflicts, entitlement, and the expected
reconnect link before the engine verifies the confirmed hosts. The reservation
repeats those checks under its locks and owns an inactive provisional link
before engine promotion.
Interactive requests and recovery share a five-minute per-attempt nonce lease.
Recovery locks one due attempt at a time through the indexed effective deadline,
commits before the bounded engine RPC, and handles at most 32 attempts per cycle.
A fresh reservation stays out of recovery for two minutes. Activation,
abandonment and deferral require the live nonce; completed receipts remain
replayable without probing credentials or recreating a disconnected inbox.
Completed receipts live with their owning user for replay; they map to infinite
eligibility and stay outside the finite-deadline recovery index.
A lease miss is re-read: completed returns the receipt, in-flight is retryable.

Transient failures defer by one quarter of the attempt's database age, clamped
to one through 30 minutes. Proven invalid, forbidden, missing or changed engine
attempts and credential rejection are terminal. Engine verification expiry
rejects an unconsumed token while preserving consumed-token replay. An HTTP
401 from internal authentication proves nothing about consumption: the client
logs an auth failure distinctly and recovery defers it. Attempts still unresolved
after 24 hours expire with a warning and an explicit span field. Each failure
is settled independently, so an old poisoned prefix cannot hide healthy work.
The reconnect retry-floor lookup keeps its original maximum over all IMAP streams.
A partial `(link_id, generation, provider_retry_at)` index includes only IMAP
rows with a retry time. The original query narrows through this index to
the link, generation and future-wait range rather than scanning the stream
table.
No passwords or database connections are retained across engine IO. Gmail, Outlook and IMAP
initialization serialize address collisions through the same advisory lock.

`enable-imap-connections` is the single user-scoped IMAP enrollment flag for
suggestion, discovery, verification and connection requests. Established IMAP
sync and authorized sends, moves and deletes have no PostHog polling or runtime
rollout snapshot. Ownership, active/reauth state, generation and lease fences,
and explicit pause/disconnect/delete controls continue to apply. Uncertain send
outcomes remain observable without resubmission. Outlook's rollout is separate.

The IMAP gateway adapts the in-process engine's stable message ids and journal
positions to the mailbox ports. It decodes MIME, sanitizes HTML, exposes decoded
attachments and calendar parts, and retains independent Sent provenance. Local
versioned drafts use the existing coordinator, scheduled delivery and attachment
materializer. Opaque upload capabilities contain the owning link id and are never
fetched as user-supplied HTTP URLs. Disconnect records engine credential teardown
as a prerequisite of local inbox purge.

IMAP keywords have no independent server catalog, so Macro keeps their display
names locally and writes assignments with the message command flow. Blocking a
sender is a local intent: reconciliation chooses an existing Junk or Trash folder
and atomically queues a recoverable move with ingestion, never permanent deletion.

### Shared mailbox framework rules

These rules came from the email crate's agent guide; the guide now links here.

- `domain/mailbox/imap_connection.rs` holds the verified-address IMAP
  connection policy, durable promotion recovery and enrollment; its ports keep
  credentials and SQL outside the email domain. Provider-bound repositories
  isolate IMAP and Outlook work without a shared rollout snapshot.
- Durable send admission supports Gmail, Outlook and IMAP; Outlook and IMAP
  delivery use the mailbox draft coordinator. A durable send failure keeps the
  compatible `send_rejected` code plus an optional typed checkpoint or status
  reason, persisted before settlement so recovery fails without another
  submit; legacy checkpoints have no inferred reason. A typed pre-DATA
  rejection is terminal, and uncertain-send reconciliation stays bounded even
  when provider reads fail.
- Projection claims stay provider-neutral and order unfinished predecessors
  within each entity or link-level event kind; keep real retry deadlines and
  the jittered two- to three-minute successor deferral as the missed-wake
  backstop. Work a claim cannot decode is deferred unchanged, never quarantined
  or deleted.
- IMAP discovery skips `needs_reauth` links and waits for a reconnect rather
  than retrying a rejected login; the claim window keeps Outlook catalog
  streams unparked for their probe. Keep an IMAP private-catalog 404 as
  `NotFound` and a successful empty catalog as `Folders([])`; neither is
  Graph's missing-mailbox diagnosis.
- Reconcile command targets with `MailboxCommandGateway::live_organization`
  before Apply and keep `organization` for cached catalog reads; IMAP refreshes
  one UID through the bounded provider pool so a retry never reuses a stale
  sync version.
- Keep paused folders in the full role catalog with `sync_enabled = false`, so
  Trash descendants keep their treatment. Persist `ImportCompleted` with the
  generation's completion marker, empty imports included; a failed message list
  refresh is best-effort and the other projection effects continue.
- Preserve typed content limits, local contention, provider pacing and
  credential health through the draft, attachment and notification ports.
  Decode settings-work kinds before dispatch, and report partial recent-mail
  results with typed omissions so healthy mailboxes stay visible.

## Queue workflows

| Worker | Domain owner | Service adapter |
| --- | --- | --- |
| Gmail operations | [message_labels/gmail_ops](../../crates/email/email/core/src/message_labels/gmail_ops.rs): pending-write ordering, partial settlement, retry and terminal outcomes | [message_labels/gmail_ops](../../services/email_service/src/outbound/message_labels/gmail_ops.rs) |
| Inbox sync | [mailbox/inbox_sync](../../crates/email/email/core/src/mailbox/inbox_sync.rs): history, catalog, recovery, deletion, upsert and follow-up policy | [inbox_lifecycle/inbox_sync](../../services/email_service/src/outbound/inbox_lifecycle/inbox_sync.rs) |
| Backfill | [backfill_jobs/worker](../../crates/email/email/core/src/backfill_jobs/worker.rs): admission, deferral, import, initialization, completion and effect leases | [backfill_jobs/worker](../../services/email_service/src/outbound/backfill_jobs/worker.rs) |
| Link manager | [mailbox/link_manager](../../crates/email/email/core/src/mailbox/link_manager.rs): probes, reauthentication recipients and link deletion, on an interactive and a maintenance queue (`LinkManagerMessage::lane`) | [link_manager](../../services/email_service/src/outbound/link_manager.rs) |
| Scheduled delivery | [scheduled_delivery](../../crates/email/email/core/src/scheduled_delivery.rs): claims, delivery fences, reconciliation and retained deletion | [scheduled_delivery](../../services/email_service/src/outbound/scheduled_delivery.rs) |
| CRM population | [crm_population](../../crates/email/email/core/src/crm_population.rs): coalescing, team admission and bounded retries | [crm_population](../../services/email_service/src/outbound/crm_population.rs) |
| CRM cleanup | [crm_cleanup](../../crates/email/email/core/src/crm_cleanup.rs): jobs, pruning, dispatch, teardown and retry | [crm_cleanup](../../services/email_service/src/outbound/crm_cleanup.rs) |
| Contact-photo upload | [mailbox/contacts/sfs_upload](../../crates/email/email/core/src/mailbox/contacts/sfs_upload.rs): mapping reuse, best-effort writes and refresh | [sfs_upload](../../services/email_service/src/outbound/sfs_upload.rs) |
| Stored-file deletion | [attachment_cleanup/sfs_deletion](../../crates/email/email/core/src/attachment_cleanup/sfs_deletion.rs): file/row deletion order and already-missing files | [sfs_deletion](../../services/email_service/src/outbound/sfs_deletion.rs) |

Gmail label renames enter `mailbox/label_rename`: the domain verifies inbox
management and a stored user label, changes the provider name, and reconciles
the renamed label from a fresh catalog. After provider acceptance it persists
`email_label_refresh_work`, reserving a lease for immediate publication. The
existing label update, projection event, and transition to reindex work commit
together. The worker resumes failed refreshes and queues keyset pages of at most
1,000 messages; a cursor advances only after queue acceptance. A crash retries
the page, and a later rename supersedes older leases by revision. No incoming
mail or history push is required. Deleting the label cascades its work. This
request never reconciles unrelated labels or catalog deletions. Durable work
retains the request traceparent, which parents each recovery/reindex turn. The API reports
whether the accepted name is visible locally; a failed initial work insertion
returns an error so an idempotent rename can be retried. Outlook category display
names are immutable.

Backfill and inbox sync share the domain's catalog, contact and pending-label
rules; inbox sync and link manager share notification-recipient selection.
Inbox sync, backfill and the mailbox projection ask for CRM populations through
the population domain's requests; none of them populates the CRM itself. The
population workers have their own FIFO queue, grouped by mailbox, and their
own database pool.
Backfill's durable publication is a separate
[domain outbox](../../crates/email/email/core/src/backfill_jobs/outbox.rs), with the
service's `backfill_outbox` facade retaining polling and cancellation.

## Persistent state

Pending-label folding, fallback restoration, batch validation and catalog policy
live in [`email_labels_core`](../../crates/email/email_labels/AGENTS.md)
(`state.rs`). `email_labels_outbound`'s `PgLabelState` and `PgLabelCatalog`
run its statements on the caller's transaction or pool. Read and starred flag
rules stay in `email_core::message_labels::flags`.

Incremental mailbox purge policy lives in `core/src/mailbox/link_manager/purge.rs`.
`outbound/src/mailbox_pg/purge.rs` supplies transaction operations over the
statements in `purge/statements.rs`; marking and deleting the link itself go
through `email_links`. Deleting the
link's row also deletes its queued `delete_mailbox` lifecycle effect, which
removal recovery keeps until then
(`core/src/mailbox/lifecycle/recovery.rs`). The default-off service flag
`enable-email-link-removal-recovery`, evaluated for `email-inbox-lifecycle`,
also lets failing Microsoft subscription cleanup end after 30 minutes, bounding
each recovery-enabled cleanup attempt at two minutes inside the three-minute
claim lease. Effect
attempts are traced regardless of the flag. Each lifecycle publisher scans for
orphaned removals every 10 minutes, using bounded pages and a process-local cursor.
An advisory lock prevents overlapping sweeps, but replicas can sweep sequentially
within that interval. Each sweep queues at most 100 deletes whose removal began
over an hour ago. Queued deletes
are resent after one hour, doubling to 24 hours, until purge removes them. A restart
revisits pages safely. The publisher owns recovery because the refresh Lambda has
no PostHog reader.

Scheduled delivery's claim classification, sent-identity adoption and retained
deletion live in `domain/scheduled_delivery/{state,identity,deletion}.rs`.
`outbound/scheduled_delivery_pg.rs` provides the transaction capabilities. Keep
SQL predicates, lock order, savepoints and transaction boundaries intact when
moving Rust policy. Preserve how the domain interprets statement outcomes,
along with error text and tracing contracts, including legacy tracing targets
that name database modules.

## Mechanical guards

The six `email-*` [ast-grep rules](../../rules/ast-grep) check domain and inbound
concrete-I/O references, raw client state, worker runtime I/O, and outbound
dependencies on inbound modules. See the [style guide](../development/style-guide.md#email-backend-boundary-checks)
for validation commands.

The rules retain explicit allowances for tests, worker startup composition,
concrete service type declarations, SQS receive/ack and envelope metadata, and a
few existing data/error types. Three adapter helpers still at old pubsub paths
are allowed by exact name: `cg_refresh_email`,
`complete_transaction_with_processing_error`, and `publish_email_event`.
The rule files contain the complete allowlists; do not replace them with a
whole-worker or whole-client namespace exemption.

These checks inspect syntax, not Rust name resolution or business policy. A
clean scan does not prove that every outbound helper is free of workflow policy.

## Remaining boundaries to review

| Area | Current location and remaining work |
| --- | --- |
| Gmail credential health | [token_source.rs](../../services/email_service/src/outbound/email_api/token_source.rs) still selects health transitions and reauthentication notification behavior around token I/O. |
| Address-book and photo storage | [sync_contacts.rs](../../services/email_service/src/util/sync_contacts.rs) retains cursor recovery, contact filtering, persistence and fan-out orchestration; [contact_photos.rs](../../services/email_service/src/outbound/contact_photos.rs) combines mapping reuse, upload and persistence. |
| Attachment and projection effects | [inbox import effects](../../services/email_service/src/outbound/inbox_lifecycle/inbox_sync/import_effects.rs), [mailbox_projection.rs](../../services/email_service/src/outbound/mailbox_projection.rs) and [upload_attachment.rs](../../services/email_service/src/util/upload_attachment.rs) retain eligibility and multi-effect decisions. |
| Invitation selection and legacy helpers | [invitation_extraction.rs](../../services/email_service/src/outbound/invitation_extraction.rs) selects inline versus attachment parts; [pubsub/util.rs](../../services/email_service/src/pubsub/util.rs) hosts legacy adapter helpers. Calendar refresh recipients are chosen by `calendar_events`' [gateway_refresh.rs](../../crates/calendar/calendar_events/outbound/src/gateway_refresh.rs). |
| Message storage composites | `email_messages_outbound` retains message ingestion/savepoints, label mapping during ingestion and parsed-read assembly, moved verbatim from the deleted `email_db_client`. Backfill job leases and completion live in `email_backfill`, contacts in `crates/email/email_contacts`, thread rows and their recomputed state in `crates/email/email_threads`, attachments in `crates/email/email_attachments`, and CRM cleanup storage in `email_outbound::crm_cleanup_pg`. Moving label state, purge and delivery policy did not remove these. |
| Other persistence-adapter decisions | [draft_transfer.rs](../../crates/email/email/outbound/src/email_pg_repo/draft_transfer.rs), [scheduled.rs](../../crates/email/email/outbound/src/email_pg_repo/scheduled.rs) and [focus_pg.rs](../../crates/email/email/outbound/src/focus_pg.rs) still need review of eligibility, authorization and read selection versus atomic storage guards. |
| Adapter composition | [inbox import repository](../../services/email_service/src/outbound/inbox_lifecycle/inbox_sync/import_repository.rs) still constructs email-crate repositories; scheduled delivery embeds a concrete read-receipt repository. Prefer host composition when separating these dependencies. |
| Scheduled content preparation | [scheduled content](../../services/email_service/src/outbound/scheduled_delivery/content.rs) and [Gmail send helpers](../../services/email_service/src/util/gmail/send.rs) retain content selection, attachment reconciliation and provider draft cleanup. |

Review these workflows individually. Preserve codecs, row mapping and atomic SQL
guards where they belong; move use-case decisions through domain ports with
behavioral coverage.

IMAP engine persistence stores folders, message metadata, remote locations, retained
journal entries, drafts, draft attachments and uploads in indexed, link-scoped
`imap_state_entries` rows. Account JSON contains only health and send admission
counters. Individual message and draft operations load selected keys; initial
folder scans use a message-id keyset and incremental scans use journal sequences.
Differential saves update only changed loaded rows under the account lease and
compare-and-swap revision. Health-only saves bypass the index rows entirely.
Upload bytes use `bytea`. Full metadata hydration is
restricted to two concurrent synchronization passes per engine instance.

Organization writes fetch the current headers and flags for one UID, validate the
observed version, and apply a conditional MODSEQ where supported. UIDPLUS COPYUID
updates the exact destination locator after MOVE. When a server omits COPYUID, a
zero-UID destination membership retains the logical identity until the next sync;
reads and writes retry instead of issuing a command against an invented UID.

Folder exclusions preserve the complete catalog, including role ancestry and
retained messages. The provider's `syncEnabled` admission flag is persisted in
`email_mailbox_folders.sync_enabled`; catalog commits create streams only for
enabled folders and retire paused streams without queuing message rechecks.
Re-enabling a folder creates a new stream while retaining its known messages.

## CRM population

- `pubsub::crm_population` consumes `EmailCrmPopulationQueue` separately from
  backfill, using its own pool (one connection per worker,
  `application_name=email-crm-population`). `CRM_POPULATION_QUEUE_WORKERS`
  defaults to 2 per task. With healthy lease renewals, six fleet slots bound
  active population work; each team's four slots are tried once, never waited
  for. The existing Redis leases last 120 s and renew every 30 s. Lost
  renewal does not cancel running work, so an expired lease can let work
  overlap after a prolonged outage; the per-process pool remains capped.
- FIFO groups serialize a mailbox while visibility holds. Team refusal hides
  the message for 5 s doubling to 1 h. Population failures back off from 30 s
  to 15 min and stop after six attempts; history pages, direct requests and
  missing or failed pending counts use 30 deliveries. This fallback counts
  lookup failures, pending reads and slot refusals too, but is checked only
  when population fails; slot errors use the team-busy backoff. Failed
  pending cleanup leaves the message for redelivery. These paths may reach the
  queue's 100-receive redrive limit. The durable outbox republishes unfinished pages.
- `util::redis::crm_population` merges hints per mailbox, address and
  `live_mail`. Unconfirmed sends retain their publication ID for producer retries;
  only confirmed queue acceptance absorbs another request. Requests during a run hand off to one new claim; failed handoff sends
  restore the current claim. The entry retains its predecessor until the next
  claim starts, so redelivery recovers even a lost handoff reply and failed
  restore. Repeated TAKE of one claim preserves requests merged during its run.
  Claims idle for an hour can be reclaimed. Lost or superseded live-mail hints are
  rebuilt from current eligible stored mail before company admission, then
  revalidated at the write. Personal contacts keep their existing early exclusion
  and single-scan path; historical jobs retain their authority.
- Backfill forwards old contact and policy messages without database reads or
  slots. Thread imports request before the write and again after commit; the
  latter send sets `uncoalesced`, bypasses pending entries and uses its complete
  hints, so it cannot absorb retryable inbox work or force an extra recovery scan.
  Both request paths merge repeated correspondents within each batch.
  Its failure is logged, never retried as a thread import.
- `pubsub::util::keep_invisible` renews visibility every 20 s alongside work,
  bounding each request to 10 s. Heartbeat failures are logged without cancelling
  population. Redelivery may duplicate work; claim checks keep settlement safe.
