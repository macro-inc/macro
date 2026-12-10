# GraphQL Normalized Cache — Design & Plan

Status: **draft / pre-implementation**

Implementation note: document-based live projections are implemented on the
local-resolvers branch; see [Live query API](#8-live-query-api). Earlier sections
describe the original cache design.
See [Testing optimistic live queries](graphql-cache-testing.md) for generated
state-machine coverage, replay commands, and remaining confidence boundaries.

## 1. Problem

We are migrating data fetching from REST to GraphQL (urql). We need normalized
caching with graphcache-like semantics, but graphcache hydrates and keeps the
entire cache in browser memory. With 10s of thousands of cached objects
(documents, email threads, channels, properties, …) that is not acceptable.

## 2. Requirements

### Hard requirements

1. **Normalized caching** — entities keyed by `__typename:id`, stored once,
   shared across queries; queries stored as link graphs over entity records
   (graphcache/Apollo-style).
2. **Bounded memory** — hot tier in memory (LRU, size-budgeted); everything
   else on disk. WASM linear memory is still browser memory, so the disk tier
   is the actual fix — Rust gives us a compact record format, deterministic
   eviction, and a portable engine.
3. **Persistence & offline** — cache survives restarts; previously-seen
   queries must be answerable fully offline. This means we persist not just
   entity records but also *operation root links* (query + variables →
   root selection links), plus staleness metadata.
4. **Both Tauri and web** — same core engine; Tauri **always** uses the
   native host (never OPFS/SharedWorker/webview storage), browser uses WASM
   in a worker.
5. **Shared cache across consumers** — multiple Tauri webviews and multiple
   browser tabs must observe one cache (single writer, shared invalidation).
6. **urql integration** — a custom exchange replacing `cacheExchange`.
   Components will eventually move to reactive urql queries, so the exchange
   must support the full operation lifecycle: active-operation registry,
   dependency-triggered re-execution, `cache-first` / `cache-and-network` /
   `network-only` policies, stale-flagged emissions.

### Derived / secondary requirements

7. **Async reads** — a disk-backed cache cannot offer graphcache's
   synchronous `readQuery`. urql's exchange model (wonka streams) tolerates
   async reads fine; imperative consumers get a Promise-based API.
8. **Schema awareness** — `GraphqlSoupEntity` is a 9-implementor interface;
   the cache needs possible-types metadata and per-type key config (e.g.
   `GraphqlSoupChannelMessage.id`, embedded non-keyable types like
   `GraphqlPropertyValue`). Schema lives in-repo
   (`static_assets/schema.graphql`) → embed metadata at build time, no
   runtime introspection. Lightweight channel-message previews are embedded
   under `GraphqlSoupChannelMessagePreview` without an `id` field; only rich
   thread rows use the normalized `GraphqlSoupChannelMessage` identity.
9. **External write API** — no GraphQL subscriptions exist; updates arrive
   via websocket-service. Expose `writeFragment` / `invalidate(entityKey)` so
   websocket handlers can patch records and trigger re-execution.
10. **Eviction & GC** — active operations pin their dependencies; memory tier
    is LRU with a byte budget; disk tier has a byte budget with orphan sweep
    (records unreachable from any persisted operation root).
11. **Cache identity & lifecycle** — namespace by `scope +
    schemaCompatibilityEpoch + cacheFormatVersion`, where **scope is an
    anonymous client-generated uuid** (localStorage), *not* user identity:
    construction is synchronous
    and offline-capable (no identity waterfall), and no PII appears in
    enumerable storage metadata (OPFS or native database filenames).
    User↔cache consistency is enforced by **identity witnessing**, split
    into two halves: *extraction* lives in the urql exchange
    (`extractIdentity: (data) => data.user.id` — the schema exposes
    `QueryRoot → user: GraphqlUser!`, viewer pattern), and *enforcement*
    lives in the engine as a schema-agnostic mechanism — writes carry an
    opaque session tag compared against the binding stored in the same
    database (`__meta:identity`), so compare-and-wipe is atomic with the
    triggering write (no stale-in-flight-write races). A mismatch wipes and
    rebinds (“silent restart”) and all active operations re-execute. Eager
    path: clear on logout. REST contact-edit responses use a separate captured
    write-session token: logout closes admission and drains admitted durable
    write/delete operations before clearing registered hosts. Independent local
    auth cleanup and server sign-out begin without waiting for this drain; reload
    and replacement admission still wait for all cleanup. A browser cache not wiped
    within ten seconds counts as a failed wipe: the scope rotates, so nothing opens
    it again, and the wipe goes on while the page lives. A native cache gets no such
    limit, as its running engine refuses a new scope. Tracked contact writes
    retain their exact physical host even if auth propagation retires the public
    wrapper, whose callbacks and subsequent operations are silenced immediately.
    Successful login
    also retires this token, drains writes and deletes only the contact records
    written by that session before refetching. This preserves unrelated durable
    queues during same-account reauthentication, while handling native account
    replacement that keeps the same client and host objects. A readiness probe
    precedes tracking so failed initialization cannot strand a never-written key.
    Logical retirement keeps narrow cleanup usable through the retained owner.
    Typed recoverable host/owner failures may reconstruct a cleanup-only host
    from the original backend/scope factory without booting a user client or queue;
    unknown failures cannot use this path. Failed repair retains
    keys/ownership, reports the failure, and leaves admission closed for retry.
    A no-op delete is not proof of storage cleanup, and a never-settling durable
    write cannot be bypassed by a timeout. Login waits for all logout wipes and teardown, not just
    normalized-cache clearing. A post-write identity check cannot
    undo a native mutation already dispatched.
    A cache stores the GraphQL schema its records were written under. An
    open under another schema keeps every record it can still read: additive
    changes keep all of them, a changed type drops only its own records and
    rows derived from them, and a renamed operation root drops every record
    (`docs/architecture/graphql-cache.md#schema-changes`). Manually bump the schema
    compatibility epoch only for cache semantics the schema cannot show.
    Discard records on compatibility-epoch/format mismatch (cache is
    disposable, rebuild from network). Every schema change keeps queued
    mutations, and so does a native epoch change or a native move from a
    format in `MIGRATABLE_CACHE_FORMAT_VERSIONS`; any other format change
    resets the file, queue included. A browser
    database's name holds the epoch, format and storage schema, so a bump of
    any of them opens a new, empty file without the old one's queued writes.

    **Key policy — presence-of-id convention**: no client-side key config.
    An output object type with `id: ID!` is keyed by `__typename:id`; no
    `id` field → embedded. The SDL is the policy (schema authors must only
    name a field `id` when it is a global identity — hence
    `GraphqlProperty.propertyDefinitionId` and
    `GraphqlSoupChannelMessage.id`); the build fails on malformed shapes.
    Soup pages return entities directly: `frecencyScore` is a per-entity
    fact shared by every view through the normalized record, and the
    per-view state is list membership and order, which live in each page's
    own `items` list, plus the Spam and Trash row (`pagePreview(page:)`),
    embedded in the thread under an argument that names the list. Optimistic membership moves patch those reference
    lists, while entity-field mutations update the shared records.

    The normalized entity contract lives on `GraphqlSoupEntity`, not only on
    its concrete implementations: `id`, `entityType`, `displayName`,
    `metadata`, `properties`, `notifications`, `isFavorited`, and
    `viewerPermission`. Queries can select shared relationships once at the
    interface level. Content remains concrete/domain-specific because its
    GraphQL shape and loading policy differ by entity type.
12. **Native-testable core** — the Rust engine is a pure crate (`cargo test`,
    no wasm) with storage/clock behind traits.
13. **Durable optimistic mutations** — optimistic GraphQL mutations are
    persisted with their replay request, restored across restarts, and applied
    strictly in enqueue order. Retryability is decided by an exchange callback;
    retryable failures retain their optimistic layer. Ten retryable server
    failures (GraphQL errors or HTTP 5xx responses) permanently fail the mutation
    through ordinary rollback so the next queued mutation can run. Transport
    failures/timeouts do not consume or reset that budget. The separate server
    failure counter survives reloads and tab handoff in pending-mutation metadata;
    `attempt_count` still counts every claim for backoff and coalescing safety.
    Settlement removes the pending mutation and counter; there is no retained DLQ.
    A response that carries its data and whose only GraphQL errors sit under an
    `effect` or `effects` field committed: the server could not read some of its
    rows back and returns the rest. Move and duplicate report unavailable rows
    to trigger recovery. Other writes omit rows that no longer exist. The queue
    settles the committed write and reads every mounted query again
    (`mutation_queue.rows_missing`) in the write's trace when its caller named
    one. A write replayed after a reload has
    no caller left, so those reads join the replayed attempt's span. Each of the
    write's saved lists is read once, by its own read in the same trace, which
    still lands when its mounted reader closes first, and the full reread skips
    it. A coordinator that owns a saved list sends the read and handles retries.
    When recovery requires a full reread, the coordinator retains the write or
    replay trace through those retries. Ordinary coalesced reads start their
    own trace.
    An HTTP 5xx response is a server failure even when its only errors are
    there, and the retry callback decides it like any other GraphQL error: the
    Soup client's policy (`graphql-mutation-retry.ts`) retries none, so a
    rename or move rolls back on the first one.
    Each queued network attempt has a one-minute timeout, comfortably inside its
    five-minute lease. A page that reloads or closes mid-attempt never settles
    its claim, so each page holds a Web Lock named after its lease owner
    (`mutation-queue-owner.ts`) while it is shown and lets it go on
    `pagehide`, as the coordinator does with its own lock, so the lock never
    keeps a page out of the back/forward cache; a page restored from it claims
    under a new owner. A runner that finds the head leased by another page's
    live owner waits for that lock, which is granted only once the page has
    been hidden or gone. It then waits one more second for a request the page
    left in flight, as long as a runner waits before it resends an attempt
    whose connection dropped (which may also still reach the server), looks
    at the head again, and releases the claim that owner holds on it then by
    deferring it with the holder's owner and generation; the engine refuses a
    release once the claim has moved on. Queue inspections therefore carry the
    head's lease; they read the whole queue, so a runner looks at most once
    per 30-second poll, plus those two looks per departed owner. A page sends
    a claim only while it still holds the owner it claimed under. Claims made
    without Web Locks, before the lock is granted, while hidden, or by older
    bundles keep their full lease, as do claims on a native app built before
    inspections carried the lease.

### Open questions

- Encryption-at-rest for cached content (email bodies/snippets will flow
  through this). Browser OPFS and native Turso files are origin-/app-scoped
  but plaintext on disk.
- Disk budget (proposal: 256 MB default, configurable).
- Memory hot-tier budget: settled at 32 MiB of estimated decoded-record heap
  (`cache_core::engine::DEFAULT_HOT_BYTES`), alongside the record count.

## 3. Current state (as of writing)

- urql usage is imperative-only: `@urql/core` + `fetchExchange`, called via
  `fetchGraphqlSoupRecords()` (`src/lib/service-clients/service-storage/graphql-soup-fetch.ts`),
  results mapped to REST `SoupApiItem` shapes and fed into TanStack
  solid-query infinite queries (`src/lib/queries/soup/items.ts`), then gated
  by a feature flag (since removed) with REST fallback. Soup lists now read
  GraphQL only, and the tanstack-level `@normy/query-core` layer is gone.
  Imperative readers now call `fetchGraphqlSoupRecords()` and map each
  record with `graphqlSoupEntity`, without a `SoupApiItem` in between.
- WASM precedent: loro-crdt via `vite-plugin-wasm`; note the documented
  dual-instantiation pitfall in `vite.base.ts` — the cache wasm
  module must be instantiated exactly once per JS context.
- IndexedDB (`idb`) and OPFS utilities are already used elsewhere
  (loro WAL/snapshot stores, `service-storage/util/opfs.ts`).

## 4. Architecture

One Rust core engine, two hosts:

```
                    ┌──────────────────────────────────────────┐
                    │  cache-core (pure Rust crate)            │
                    │  • GraphQL doc parsing (apollo-rs)       │
                    │  • schema metadata (build-time codegen)  │
                    │  • normalize / denormalize               │
                    │  • dependency index (op ↔ record keys)   │
                    │  • hot tier: LRU record store            │
                    │  • Storage trait (async KV + scans)      │
                    └───────────────┬──────────────────────────┘
              ┌─────────────────────┴──────────────────────┐
              ▼                                            ▼
┌───────────────────────────────┐        ┌─────────────────────────────────┐
│ BROWSER ONLY: wasm-bindgen    │        │ TAURI: native engine in the     │
│ module in a worker;           │        │ Tauri host process (Rust);      │
│ Turso over OPFS               │        │ no webview storage ever         │
│ (storage entirely in Rust)    │        │ • naturally shared across ALL   │
│ • one coordinated engine     │        │   webviews/windows              │
│   owner across browser tabs   │        │ • Turso filesystem storage      │
│ • unsupported browsers use   │        │ • glue over invoke + channels/  │
│   a storage-free no-op host   │        │   events                        │
│                               │        │                                 │
└───────────────┬───────────────┘        └────────────────┬────────────────┘
                └──────────────────┬──────────────────────┘
                                   ▼
                  ┌────────────────────────────────────┐
                  │ JS glue: transport-agnostic async  │
                  │ RPC client (`CacheHost` interface) │
                  │ • normalizedCacheExchange (urql)   │
                  │ • imperative read/write/invalidate │
                  └────────────────────────────────────┘
```

### 4.1 Why the engine lives outside the page

- Keeps main thread free (normalization of large pages off-thread).
- A worker is the natural place for a shared single engine instance
  (SharedWorker) and keeps wasm out of every page context.
- On Tauri we do **not** use SharedWorker or webview storage at all —
  support is inconsistent across WKWebView/WebView2/Android WebView, and
  webviews can't share a SharedWorker across windows. The Tauri host process
  is the shared singleton: it gets us the multi-webview requirement for
  free, with native Turso filesystem storage instead of webview storage. The
  wasm/worker path is **browser-only**.

Each tab return starts a new engine worker. The owner page keeps the engine's
compiled `WebAssembly.Module` and passes it to the next worker, which then skips
the download and, more importantly, the browser's lazy recompilation of every
function on first call. The module is keyed by the asset URL it was compiled
from and travels on a port of its own (`worker/compiled-engine.ts`); it cannot
pass through the coordinator, which is a different agent cluster. If the module
cannot be passed or instantiated, the worker loads the engine as before.
The page also compiles the engine before its first worker exists, starting
before its liveness lock, since a page that becomes owner otherwise downloads
and compiles only after the lock, the coordinator and the election. A page the
coordinator registers while another visible tab owns the cache drops that
compile.

### 4.2 Multi-consumer strategy (browser only)

**Decision: Turso-backed persistence over OPFS, with one coordinated engine
owner across tabs.** The coordinator routes every request to the current
engine worker and replaces that owner after abrupt loss. Browser worker links
use Effect's scoped worker transport (`Worker` plus the
`@effect/platform-browser` parent/runner adapters): Effect owns readiness,
message-loop fibers, typed transport failures, and close framing. The elected
engine also tracks every admitted request in a scoped `FiberSet`; graceful
drain waits for that set to empty before closing the core, runner, and worker.
The cache's validated envelopes, request ids, Web Locks, owner epochs,
heartbeats, and replay policy remain application-owned. A normal `pagehide`
uses a fenced navigation-departure message: the page terminates its dedicated
worker, but the next owner opens the existing OPFS database. A page that leaves
without saying so (a killed tab, a departure message that arrives after its
liveness lock is released) or disposes its cache stops its worker the same way
and is treated the same; a wipe already due stays due. The engine's
port is not ordered with its page's, so a report it sent just before can be read
too late and is then ignored. Only an engine failure
reported by a page or seen by the coordinator **after the database open grant**
selects `wipe-before-open`. A missed heartbeat alone is not owner loss: background tabs and their dedicated workers may be suspended while the
SharedWorker still runs. The coordinator asks the browser whether that engine, by
the client ID it reported when ready, still holds the physical owner Web Lock: the
engine of another build may hold a lock of the same name. A held lock (or a failed
probe) retries the heartbeat without changing epochs or touching storage. A
released lock confirms silent worker termination and triggers the usual fenced
recovery, which opens the existing database if another context holds the lock by
then, as that one judged what the dead engine left. If the
page's liveness lock is released too, the page left; the coordinator
looks for it after a heartbeat interval, and also before an opening deadline ends
an owner, and looks three times when looking fails. An answer, a hidden page or a
departure that arrives meanwhile changes nothing: the engine is gone. Read deadlines
still bound callers waiting on an unresponsive engine outside a visibility handoff.

Protocol v10 reports tab visibility and epoch-fenced read states: `ready`,
`waiting`, and `blocked`. A visible owner stays put even if another visible window
gets focus, and one that hides for less than a second keeps serving. After that,
while another tab is visible, stop routing new work into that engine and ask it
to drain. While no other tab is visible, a hidden owner keeps serving for up to
three minutes (`HIDDEN_OWNER_IDLE_MS`), so a tab switched away from and back
keeps its engine and its cache generation; a tab shown or opened meanwhile
brings the drain forward to the end of the owner's first second, and a drain
once due stays due. Three minutes is below the five after which Chromium may
freeze a background page. The owner is kept only where a page is frozen after
being told (Chromium's `freeze` event, detected by `navigator.userAgentData`)
or is not frozen while hidden (desktop Gecko). A page that hears `freeze` while it runs
the engine leaves as for the back-forward cache (the database is kept) and
joins again on `resume`, telling its page the queue may have been reset: a
property save pending on that page then fails as interrupted, though the kept
queue may still commit it. A page frozen while its host retires gracefully
leaves at once, as on `pagehide`: a write that retirement was waiting on fails
as of unknown outcome on that page, and may still be in the kept queue. WebKit can suspend a hidden page without a word, and a
suspended owner keeps the database from every tab, so there, and in Gecko on
Android, a hidden owner still drains after a second. The drain records `hidden-drain-for-visible-tab`
or `hidden-drain-idle-limit` with how long the owner was hidden. An engine
already loading/opening first finishes startup before draining, and the time its
page was hidden meanwhile counts. The runtime waits
for admitted work and closes OPFS before acknowledging. Only then may another
eligible visible page acquire the owner lock and open the existing database.
A drain is looked at every five seconds in which some page is visible, or a newer
build waits for it. One whose lock is free, after a heartbeat interval for its
`engine-drained` to arrive, and one still draining at the third look, 15 s in, are
ended as if their page had left (`ownerEvent: drain-timed-out`), so the next owner
opens the existing database: a drain never ends in a wipe. A frozen one keeps its lock until it thaws or its page goes, and the
next owner then runs into the lock's own time limit.
Clients and their subscribers stay connected; an explicit page disposal can join
the same drain and retire that page normally. A host disposed before it is ready
leaves like a navigating page instead: it keeps the database and the cache scope,
rejects its requests with `host-disposed`, and reports an admitted enqueue as
uncertain.

If no eligible tab is visible, the coordinator enters `parked` with no engine.
Background cache work queues until a visible page resumes ownership; it never
starts a replacement in a hidden tab. A first-ever hidden registration also parks
without touching storage. If an in-progress startup becomes all-hidden, pause its
phase watchdog rather than misclassifying browser suspension as failure; resume
the phase budget when a visible consumer returns. Parking retains the required
open/reset action: it does not erase a reset requirement established by a real
failure. Storage identity and version are unchanged. A ready recovery epoch
publishes its storage outcome before immediately draining or parking, so hosts
invalidate reset data/leases even if the next owner only opens existing storage.
Reset completion accounting likewise follows accepted readiness, not whether
that epoch remains active; its read pause stays in force during the drain.

Catch-up writes keep their individual transactions and replies, but the
coordinator coalesces broad `cache-changed` and `cache-hydrated` hints across its
accepted in-flight backlog. The engine's local queue is insufficient: separate
MessagePort deliveries can make it look idle between queued commits. Each channel
keeps its latest revision and the union of search buckets, and its authority
generation only when every hint it replaced shares one (otherwise none, so
subscribers refresh broadly); an unscoped hint stays unscoped, and hydration never becomes an authoritative invalidation. Publish when
the last outstanding commit sends its hint or the remaining replies drain,
including failed/no-op tails. A batch also flushes after 64 completed requests so
continuous traffic cannot starve subscribers. Single-request updates, reset fences,
query dependency pushes, and mutation settlements remain immediate. Flush accepted
hints on owner departure/failure and when the last waiting caller leaves; never
carry them into another engine's revision space. `graphql_cache.change_batch`
records how many hints each coalesced broadcast replaced, without payloads.

While parked or transitioning, `waiting` pauses read/init deadlines without
creating a second page-side request queue. Reads, writes, and teardown retain
coordinator admission order, except that a typed search (a `search` with a
query) reaches a new engine first and, inside the engine worker, runs ahead of
list rereads and past generation checks and operation teardowns. It registers
nothing and writes nothing, so those fences do not order it; it never passes
`init` or `clear`, nor a change made on this device queued ahead of it, nor a
permission transition (`transition-authority`) that could retire records. A
transition that repeats the policy the engine last reported as settled, at the
generation it expects, changes nothing (a generation keeps a set policy, and
any other change issues a new one), so a search passes it like a generation
check: every booting tab sends one. It can
run before a network write queued ahead of it, returning rows that are only
older; that write's cache change then refreshes the list.
The record reads that load the rows a typed search named (`read-records-by-keys`
with `priority: 'typed-search'`, set by Quick Access through `searchRowHost`)
rank with it: they run ahead of list rereads and past the same fences, since the
search is not answered for the user until its rows list. Like the search they
can run before a network result queued ahead of them, whose cache change then
refreshes the list. The list keeps those rows until that refresh, so a row read
that arrives while a change made on this device is queued (an optimistic
mutation or its settlement) orders like any other record read instead.
The filter read that checks which of a typed search's cached email threads
are shared with the viewer (`entity-filter` with the same priority, never one
with a `liveQuery`, which registers a view) ranks the same way.
The desktop host ignores the field, and its entity-filter command never
receives it, since released native builds reject unknown request fields.
Rereads of mounted queries are `user-visible` reads, ahead of ordinary ones. A
query that feeds app state rather than a view sets `backgroundReader` in its
operation context and is reread at ordinary rank, behind the views on screen;
the notification feed (500 entities with their notifications) does.
An operation's teardown orders only the requests about that operation
(`worker/operation-order.ts`): those queued before it run before it, those
queued after it run after it, and a read never shares an answer across it.
Other requests pass it by priority, and a remount's read lends its priority
to the teardown and the read it waits for.
The engine worker does not start a request the moment it arrives. The browser
delivers one message per task and engine calls run to completion, so a request
started on arrival usually finishes before the next is seen: the queue would
rarely hold two and its priorities would rarely apply. The worker instead yields
to its event loop before starting (and again after each request), repeating
while requests keep arriving (up to a bound), and then picks by priority. A
typed search with nothing else queued starts at once. A visible consumer starts a one-second read budget
covering drain/startup/resume; changes of candidate do not extend it. If everyone
hides again, cancel that budget: the next visible consumer starts a fresh one. On
expiry, `blocked` allows ordinary query network
fallback (`cache-only` still never forwards) without repeatedly paying ten seconds.
Only read callers are canceled, not admitted engine work or writes. A typed
search already sent is the exception: it has no network fallback, so it stays
queued and the replacement engine answers it. It gets the ordinary read
timeout from the moment reads are blocked, so an owner change that never
completes still ends the wait with the same refusal. One issued while reads are
blocked is refused like any read, and Quick Access replays it. `search` takes an
`AbortSignal`: a caller that has moved on to another query aborts it and the
host stops waiting, though the coordinator may still run its copy. Readiness
restores deadlines and refreshes dependency registrations with preserved-storage
semantics, including when startup finishes on its original owner.

The second covers an owner change. A read that waits for an owner for any other
reason (the first startup, a recovery) ends after ten seconds in which its page
is visible, with `CacheRequestTimeoutError`; reads sent once an owner is ready get
their ten seconds for its answer, as before. A cache-only reader has nothing to
turn to, so it tells the two apart (`isOwnerHandoffBlockedError` or the timeout)
and asks again when `onOwnerReady` reports that the owner answers: after a start,
after a replaced engine's handshake, and after an owner change that was called
off. `onCacheGenerationChanged` reports replaced engines only.

A replacement also invalidates document-read cursors and in-flight snapshots.
The exchange retries a still-current read once against the new generation instead
of dropping its only result: urql deduplicates a reexecution while that operation
is still pending. Teardown, remount, and newer cache/network results still fence
old reads. This applies to initial queries and affected watched rereads; continued
churn uses normal request-policy handling. Cache-and-network never forwards a
second request for this retry, and cache-only/replacement-registration-only reads
never gain a network fallback. The anonymous page-side `graphql_cache.read_retry`
span times the extra read without exporting query contents or identities.

Live notification receipt must not wait for this storage pause. The
`notificationReceiptExchange`, placed between the normalized-cache exchange and
the subscription transport, publishes notification callbacks before persistence
in both cached and uncached clients. The normalized-cache exchange still applies
subscription effects serially before cache-dependent channel reconciliation.
Resuming storage never republishes the notification callback. `notification.receive`
spans record the notification ID, patch type, and page visibility without content;
listener failures mark this span while remaining listeners still run. Result-local
weak context links `graphql.subscription.cache_queue` (the wait behind earlier
subscription effects) and `graphql.subscription.cache_apply` (cache application,
including parked-storage waits) to that receipt, even after its immediate span
ends. Cache failures mark the application phase without recording payloads or
replaying delivery. This context never enters GraphQL extensions or the wire.

A subscription whose payloads no reader takes from the cache opts out of these
effects with the exchange's `isUncachedSubscription` option; its results are
delivered unchanged. `ActivityUpdates` is one: a push only tells mounted
activity queries to refetch, and a bulk upload or delete sends one push per
item to everyone with access. Writing each would advance the revision and make
open lists and broadly registered live queries read again.

Already-sent HTTP mutations may finish while parked. Their local commit, rollback,
or defer requests wait for storage and retain their position ahead of later
claims. Accepted settlement requests survive their caller disconnecting; their
orphaned replies are dropped, not their known outcomes. This queue is still
coordinator memory, not durable storage: loss before acceptance or loss of all
contexts/coordinator still needs the existing uncertain-outcome and server-side
idempotency protections. Parking never reports an unpersisted enqueue as durable.

The read budget never kills an owner, steals a lock, wipes storage, or replays a
write. A write still queued in the coordinator after 30 s in which some page is
visible is refused with `write-not-admitted`: no engine ever got it. So is one
its page has held for 30 s of its own visible time while its host waits for a
handshake (a first owner, or an owner change that blocks reads): the page never
sent it (`QUEUED_WRITE_TIMEOUT_MS`, `isRefusableWrite`). A write already sent
to a coordinator that stops running waits until it runs again. The exchange
returns that as the mutation's error, whatever else changed meanwhile, and never
sends it to the API, where it would overtake writes made since. Settlements,
removals and the queue's own bookkeeping keep waiting. Owner telemetry adds `park-started`, `parked`,
`unpark-started`, and `unpark-completed` alongside the `visibility-handoff-*` events.
The backend-free `parking.browser.e2e.ts` exercises physical release, retained
clients/storage, a query admitted while parked completing across replacement
without network fallback, a response settled after parking, and notification
receipt while parked without duplicate delivery when persistence resumes, and
five queued catch-up commits producing one visible-cache refresh on return.

Every departure rejects already-routed optimistic enqueues whose replies were
lost as `admitted-enqueue-uncertain`, including requests from surviving tabs.
An engine epoch fence does not undo a committed queue entry, and neither does a
recovery wipe (4.3). The exchange must neither retry those
enqueues nor forward them directly to the API. Requests queued at the coordinator
but not yet routed remain eligible for one dispatch to the replacement engine;
late old-epoch responses cannot settle the rejected requests.

Any other request its owner left without an answer, drained or lost, is refused
with `owner-epoch-lost`. A page still starting asks the next owner again and
keeps its callers waiting, and so does an authority read, which startup waits on
after the handshake. An authority read also waits out a suspension in the
back/forward cache and a coordinator restart, so neither makes a starting page
drop its host. Reads and writes are not replayed. During a handover the
coordinator announced, a host told its owner was lost keeps sending it requests,
which wait there for the next owner.

Safari can recreate the SharedWorker global while retaining a page's MessagePort,
including when another tab closes. A second Effect ready frame is a transport
reset, not a duplicate initial handshake: the page retires its orphanable engine
and connection, then re-registers and initializes against the new coordinator.
The same host and subscribers survive. Pending operations reject without replay;
an admitted optimistic enqueue is reported as uncertain so it cannot fall through
to a second API write. Durable storage and the cache scope are preserved, while
live-query dependencies and revision checkpoints are invalidated after reconnect.
Restarted startup is bounded by the registration retry budget. A restart that
cuts startup off, restarts that use up `COORDINATOR_CONNECT_ATTEMPTS`, and a
registration whose every attempt met a restarted coordinator all reject with
`CoordinatorRestartedError` (`owner-epoch-lost`), which preserves the database
and scope and which page recovery retries, without the "Local cache unavailable"
toast. The `graphql_cache.owner` event records
`ownerEvent: coordinator-restarted`.

A restart reconnects at once. A coordinator that restarts again before a
connection has lasted a minute (`COORDINATOR_HEALTHY_MS`) would have the page
reopen its engine and reread every view each time, and Safari has kept that up
for many minutes, up to four times a second. So each repeat waits before reconnecting: 1 s,
then twice as long each time up to 30 s, as page recovery backs off, and a
hidden page waits until it is shown. The host waits suspended, as in the
back/forward cache: requests are refused at once, so the page uses the network.
Writes refused meanwhile, live updates among them, never reach the cache, so
when the wait refused one the handshake after it calls `onAvailable`, and the
page recovers as after an outage: Soup subscriptions restart and active queries
refetch. The event also records
`restartReason` (`ended`: the coordinator's lock was freed; `closed`: it sent
`connection-closed`; `ready-again`: a second ready frame; `unanswered`: no
`pong`), `restartCount` (restarts since a connection lasted a minute),
`backoffMs`, `uptimeMs` (how long the ended connection had lasted) and
`pageHidden`.

A coordinator can also end without a word: Chromium ends it with the process of
the page that started it. No port closes. The coordinator holds a Web Lock of its
own for its life and names it in `registered` (`coordinatorLockName`); each page
waits for that lock, shared, and takes being given it for a restart, as above. A
coordinator that cannot take its lock works without one, and its end goes
unnoticed until a connection that brought nothing for as long as an unanswered
request, or while the host waits for an engine, is asked with a `ping`. No
`pong` within five seconds is handled as a restart. A coordinator that drops a
page's port after a message it could not read (`messageerror`) tells the page
with `connection-closed`, which is handled the same way.

A browser can also stop answering under a SharedWorker's name: Firefox sometimes
does after the process of the page that started it crashes, until every page of
the build is closed. So the name has a *generation* (`CoordinatorGenerations`):
0 is the plain name, and any other, a time in milliseconds so that it is never
used twice, is appended to it. A coordinator's lock names its generation, which is
how a page finds the newest that runs; without one it uses the last it knew. A
page whose registration is not answered goes to a newer generation if one runs,
asks the same again while that one's lock is held (it may only be slow), and
otherwise, or for its last attempt, starts a generation under a Web Lock that
gives one page at a time the turn. Pages that wait for an answer look once a
second for a newer generation and go to it at no cost in attempts. A coordinator
that takes its lock first looks at the others of its scope and build: it ends
itself under a newer generation, and it ends the older ones by stealing their
locks, which also tells the pages of one that hangs. An ended coordinator drains
its engine, whose page may be stuck, tells its pages with `connection-closed`, and
closes its worker. Through all of it the owner lock keeps two engines off one
database. A lock list the browser does not give within five seconds
(`LOCK_QUERY_TIMEOUT_MS`) is unknown, and then no page renames: it looks before
it takes the turn and again with it. Only locks held exclusively count as running,
since a page that watches one is given it in shared mode when its holder ends.
`ownerEvent: coordinator-renamed` and `coordinator-replaced` record both.

A handshake nobody answers in its startup phase's time is treated like a lost
connection: the same host connects again, within the same budget, and then ends
with `request-timeout` and the database kept. `graphql_cache.owner` records each
as `ownerEvent: startup-unanswered`. An authority read a ready owner leaves
unanswered waits for a `ping` that is out, whose five seconds count only while the
page is visible, and is then asked again, twice, before it ends with
`request-timeout`, so the page can start over on a new host.

Protocol v6 separates startup into asset loading, taking the database owner
lock, and database opening. The engine loads/compiles WASM without touching OPFS
and reports `engine-assets-ready`. It then takes the owner lock only if it is
free (`ifAvailable`), never queueing behind another holder: a busy lock is retried
for about ten seconds with `owner-lock-busy` reports. Once it holds the lock it
reports `owner-lock-acquired` and waits for the coordinator's `open-engine` grant;
the coordinator records that storage may be touched before sending this grant.
Pre-grant failures, including every failure while taking the lock, preserve the
current open/reset requirement; an earlier required wipe is never forgotten.
Startup phase budgets are relayed to every page, including late joiners: asset
loading gets five minutes, taking the lock gets the retry window plus five
seconds, and database opening gets twenty seconds, plus a five-second page
response grace. Ordinary read deadlines remain ten seconds. Coordinator
registration gets sixty seconds per attempt, ten on a page that registered before,
with three attempts separated by 100 ms and 200 ms waits. Safari can abort a shared worker's download when its
creating page leaves, then briefly reuse that failed startup for immediate
retries. These waits let the browser retire it without changing the worker name,
URL, or storage scope; only an attempt that nobody answered changes the name, as
above. Navigation and disposal cancel the wait; no new adapter
is created by a canceled initialization, even if its timer already fired.
`graphql_cache.registration_retry` reports the wait duration, retry number,
triggering error class, and whether the wait completed or was canceled. This is
separate from a repeated-ready restart.

Retries are bounded in rate, never in number. The coordinator opens the database
again after every failed attempt: at once after the first loss, then after
100 ms, doubling to thirty seconds, each time with the open or wipe the last
attempt still owed. An attempt counts as failed until its engine,
answering heartbeats, has also answered a request beyond the handshake or been
open for thirty seconds. Five failed attempts in a row, a busy owner lock, or busy
files start an **outage**: the coordinator tells every page `cache-unavailable`
with a reason, refuses queued reads and writes with `owner-lock-unavailable`, and
goes on. A page that is shown, or registers visible, starts the next attempt at
once. It keeps startup handshakes and mutation outcomes for the engine that ends
the outage.

A page's host is **paused** through an outage: `disabled` and `paused` are both
true, `getGraphqlSoupCacheHost()` returns nothing (reactively), and reads and
writes fail at once so callers use the network. The client, its socket, its queue
and its subscribers stay. A handshake with a later engine ends it: the host
serves again, subscriptions start over, and every mounted query asks the network
again, since neither the cache nor the view has what was pushed meanwhile (once
online, if the page is offline). Recovery proves the queue readable at once, also
while the page is offline or hidden, and stream listeners then refetch as after a
socket reconnect. A logout or login that meets a paused host starts no other for
its storage: the logout rotates the scope, the login's repair fails. A pause loses a live query's
registration like an owner change does, and keeps the CRM authority's
generation.

A host whose transport failed ends with `CacheHostFailedError` (or the
typed error it failed with) and leaves its scope and database as they are: no
handoff, drain, timeout or transport failure quarantines a scope. The network
fallback retains the known authority for the same signed-in account, so a lost
transport does not retire user info or remount authenticated views. It verifies
access again against that policy; actual team changes and denials still retire
content, and a replacement host supplies its own fresh authority. Pages retry it,
and coordinator-restart and unanswered-startup failures, on reconnect,
foregrounding, or explicit draft Retry, with jittered exponential backoff capped
at thirty seconds. Draft writes stay blocked until the replacement opens and
inspects the preserved mutation queue. A read refused because the database was moving
between owners (`owner-handoff-blocked`) leaves the host running, so recovery
proves that same host readable on its next attempt instead of registering
another. So does a restart that only lost its request: its owner was lost, the
page was suspended, the read timed out, or the page replaced the host meanwhile.
When a host fails during a restart, the failure it reports decides, not what the
restart then rejects with. A native engine's unknown failures still require
explicit recovery or an update (the compose banner offers Reload then); retry
never rotates the scope or clears persisted data. A page whose build was
superseded (`cache-superseded`) never retries: an older build never opens a
database a newer one took, so the page waits for the reload prompt. A successful
restart does not reset the backoff on its own; the count and backoff reset only
once the restarted cache stays up for a minute. `graphql.cache_recovery` records
each attempt and its failure, `graphql.cache_recovery_relapse` a restarted host
that failed before staying up, `graphql.cache_off_past_limit` a cache that was off
for five minutes while its page was visible, with the attempts made
(`CACHE_OFF_LIMIT_MS`; the page goes on), and `graphql.cache_recovery_stopped` why
a page stopped.
Cache failure telemetry adds `cache.error_name` and `cache.error_detail`, each
from a fixed list (`describeCacheError`), so the message itself never leaves.

A build's coordinator has its build time (and its generation, see above) in the
SharedWorker name, so builds
use separate coordinators even when their coordinator script URL is identical.
This keeps each build's tabs attached to its matching engine and GraphQL schema.
The database identity stays shared across compatible builds; the newer build
takes it over. Pages use the same build time (`__APP_BUILD_TIME__`, stamped by
Vite) in the worker name and when they register. When the lock stays busy while
tabs of another build are alive (liveness locks of tabs this coordinator never
registered; a departed tab's lock can outlast it), the coordinator posts a
takeover request on the cross-build channel
`graphql-cache-takeover:{database name}` (`coordinator-takeover.ts`, a contract
every later build must keep). Only builds that open the same database join it,
and only the coordinator whose engine holds the database, or is opening or
draining it, answers:

- **Yield**, if the requester is strictly newer. Every tab registered there gets
  `cache-superseded`, and later requests are refused with the
  `cache-superseded` error code rather than `owner-lock-unavailable`. Each page retires its host to the network. A
  queue head a page claimed is on its way to the server, and only this build
  can settle it, or a page of the newer build sends it again. So the
  coordinator answers `yield` but keeps an engine serving this build until
  every claimed head is settled (an answered commit, rollback or deferral
  under its lease, a `clear` or `reset` queue, or the claim's lease ended), no
  claim or enqueue is still on its way to the engine, and no claiming page is
  left; or until `SETTLEMENT_WAIT_MS` (70 s, past the runner's 60 s request
  timeout) has passed, from the takeover and again from each claim the wait
  sees, up to `SETTLEMENT_WAIT_LIMIT_MS` (140 s). It holds
  `claim-next-mutation` meanwhile, and refuses enqueues as
  `owner-lock-unavailable` (so the page sends them itself and keeps its host)
  once a claim could no longer get its full wait before the limit. An owner
  that drains or leaves during the wait is replaced as usual, unless the
  replacement would wipe the database, and a settlement the lost owner was
  writing, or one whose page has gone, goes to the next engine. With every tab
  hidden, the wait starts an engine in a hidden tab rather than parking, so a
  settlement still has somewhere to land. Outside the wait, while a head its
  pages claimed is out or its settlement waits for an engine, a hidden owner
  with no visible tab to take over keeps its engine, and an owner that leaves
  with every other tab hidden is replaced by a hidden one (a tab sending the
  answer first), until the head settles or its lease ends: a parked build
  holds no lock, and a newer build would open the database without asking.
  A hidden tab may be frozen and never open that engine, so one still loading
  its assets after `HIDDEN_SETTLEMENT_STARTUP_TIMEOUT_MS` (30 s) is given up
  for another tab when there is one, and another tab shown before then starts
  its own (handing over instead if that one would wipe a database a newer
  build waits for). Nothing tells a frozen page from a slow one: a newer build
  that opens within that window takes the free lock, and a hidden tab slower
  than it is given up. On the page, a head claimed before
  retirement settles through the host that claimed it
  (`createRetirableCacheHost` pins it until the head settles or its lease
  ends), and a retired host refuses any other settlement
  (`CacheSettlementUnwrittenError`) rather than acknowledging one it did not
  write; its attempt ends `ack-lost` with `LOCAL_SETTLEMENT_UNWRITTEN`. The
  wait records the `settlement-wait-started` and `settlement-wait-ended`
  owner events. A head still out after the wait, or whose coordinator restarted, or
  out when the owner's engine crashed just before a newer build opened (the
  lock is free until the coordinator notices), stays
  queued and is sent again, at least once as on any lost page. A
  running engine is then drained, within the same limit as any drain (15 s), so
  what it was given settles; it then releases the owner lock. An enqueue that
  was already sent and still has no answer is reported as uncertain rather than
  sent again, because it may be in the durable queue that the newer build
  replays. Nothing is elected again. The requester's engine, still retrying the lock, opens the same
  database with its data and queued mutations. A holder whose engine is still
  opening or already draining the database (hiding its owner tab starts a
  drain, and opening the requesting tab usually hides it) answers at once but
  supersedes its tabs only once that engine is ready or has drained, so no
  engine is interrupted while its files may be changing. If that engine is
  lost first, the promised handover completes in place of the reset election,
  so a build never wipes a database it agreed to hand over.
- **Keep**, if the requester is not newer. The reply carries the holder's build
  time. A holder of the requester's own build keeps the database only until it
  closes, so the requester goes into an outage and tries on. Any other holder is
  newer, and the requester's tabs are superseded.

A superseded page offers a persistent reload prompt. It reloads by itself only
while hidden, online, not holding work (a call, an upload or a message being
sent, via `holdAutomaticReload`), and not focused on a text field that holds
text.
Otherwise it retries the next time it is hidden or comes back online. A page
that registers with a superseded coordinator later, for example after a
rollback or from stale HTML, is told the same. Its reload could land on the same
build again, so a tab reloads by itself once per build
(`reloadForSupersededCache`) and after that only when its prompt is used.

A coordinator that holds nothing but gets a request from a newer build sends
its tabs there too, without answering. An unanswered request is posted again
every second while the engine keeps retrying the lock: the holder may be
between owners, or parked with the lock already free, and the requester's own
retries then take it. When a holder of the same build keeps the database, or
when the engine exhausts its retries (builds from before handover never answer,
so their holders cost that whole wait), an outage starts (above), without toast
or error report. The notice carries why, as
`unavailableReason`: `owner-lock-timeout` (the engine gave up on the lock),
`no-takeover-channel` (no BroadcastChannel to ask the holder), `holder-kept`,
`files-busy` (below), or `recovery-failed` (five attempts failed); a newer build
taking over is `superseded`. The
coordinator records it on its `graphql_cache.owner` event, the page logs one
`graphql cache failed closed` warning per reason with `cache.unavailable_reason`
(inside an anonymous span, so it carries no user id), and recovery spans that
fail on it carry the same attribute. Worker events reach the reporter over a
BroadcastChannel every open build shares, and a reporter drops an event with a
field its build does not know; adding `unavailableReason` therefore moved the
channel and its reporter lock to `v2`, so an older build's reporter never drops
this build's owner events. Nothing waits in line for the lock, and a
build only ever yields to a newer one. A rollback therefore leaves the
rolled-back build's open tabs uncached until they reload after the newer tabs
close, instead of reloading tabs in a loop. An owner the browser froze before its
drain ended keeps its lock and files until it thaws or is discarded; stealing
them could corrupt the database, so the outage lasts as long.

The browser can also hand the owner lock to the next engine before a departing
page's terminated worker has let go of the database files. Production logs show
that gap outlasting two seconds after a reload. Every holder of these files
first holds the owner lock, so a busy file seen while holding it is a predecessor
still exiting, not damage. The OPFS adapter waits up to ten seconds for busy
files within one open or wipe. If they stay busy, the engine reports
`storage-busy`, and an outage starts as above. The coordinator keeps that
attempt's open or wipe requirement instead of escalating a failed open to a
wipe, which could not remove open files anyway.

The physical database name embeds the storage versions,
`graphql-cache:{scope}:s{epoch}.v{format}.t{storage}`, so builds with different
compatibility epochs, record formats, or storage schemas use separate files and
owner locks instead of resetting each other's data. Builds at the versions in
use when names began to embed them (epoch 3, format 3, storage 11) keep the
unversioned `graphql-cache:{scope}`, so that change moved no database and the
next build still replays its queued mutations. Once an owner is active and no
other build has live tabs, the coordinator lets that page delete stale
databases of its scope: names for versions no newer than its own that it does
not open, which includes the unversioned name once the versions move past it.
A newer version is kept, because its build may come back after a rollback. The page lists OPFS and, only if a stale name exists,
starts a disposable worker (a file Turso cannot read may poison its OPFS
registry) that deletes each stale database whose owner lock is free and whose
`mutation_queue` is empty. Databases still queueing mutations, whose queue
cannot be counted, or whose side file (4.3) holds a queue, are kept and reported.

Browsers missing the required worker, lock, or OPFS
capabilities use a storage-free no-op cache host. Tauri
detection selects the native transport before browser capability checks. All
paths remain behind the same `CacheHost` interface.

### 4.3 Storage backends

| Backend | Host | Notes |
|---------|------|-------|
| Turso over filesystem IO | Tauri native | records, search projection, mutation queue, optimistic layers, and metadata; WAL mode |
| Turso over OPFS | browser | the same frozen schema behind the OPFS IO adapter and coordinated worker lifecycle |

Normalized records are serialized with `postcard` into `records.value`, behind a
one-byte encoding tag: records of 256 bytes or more are stored deflated when that
is smaller, and everything else stays raw. Other persisted payloads (queued
mutations, optimistic layers, projections) remain plain postcard. On native, a
format bump that only changes the record encoding carries the previous file
forward by dropping records, search projections, index facts, and calendar
ranges — all refetchable — while keeping queued mutations, optimistic layers,
and their projections; a browser opens a new database name instead, as above.
Native storage then compacts the migrated file with `VACUUM INTO`, so the
upgrade reclaims the space instead of leaving freed pages behind; a compaction
that fails tries to keep the migrated file as it is.
A recovery wipe in the browser keeps the mutation queue. Under the owner lock, the
engine about to wipe opens the old database, copies what it queues (rows with their
IDs, leases and attempt counts, their optimistic layers and shadows, the aliases
they use, the account binding, and the stored GraphQL schema their overlays were
made under) into a side file, `{database}-salvage`, and
flushes it before it removes the database. The next open queues the copy again
before it serves its first request, in one transaction that also records that this
copy was taken, and then removes the side file. An engine may die between any two of
these steps: the next one finds the old database, the copy, or both, and a copy
already taken is never queued twice while its database can say so. A wipe that takes writes the side file does not hold
(unreadable, given up, or no room for the copy) notes that and their number in the
side file first, in room the copy and the read before it reserved, so the open that
follows tells it even when this engine dies; a disk that had none of that room left is
the exception, until the wipe has made some. A copy the old database had taken already, as far as
that database can still say, is forgotten; one that may have been taken, because
the database lost what it says or one of its two files, is queued but called
`partial`. Only a side file that refused the note of its import and could be neither
removed nor emptied, or one whose database then lost both files, passes for a copy
nobody took. A wipe holds the side file open from before it reads the queue until
it is done, unless it had to remove a copy it could not rewrite; one that finds
another context at it waits, and leaves the database as it is when that takes too long. An open that lost something leaves the side file saying so, and only that;
the engine removes it (`queueLossTold`) at the first request or heartbeat after
`engine-ready`, which shows that the coordinator took it and so told its pages, and
until then every later open tells it again.
A database with one of its two files gone is noted there as a loss too before it is
opened and reset, even when no copy says what it queued. A side file that cannot be read three times over is given up as
`unreadable` rather than queued behind newer writes later; only one that can be neither
removed nor emptied then can still come back, behind them and as `partial`. Records, the
projections and index facts the server's answers gave them, and everything else
refetchable are not carried; only the pending writes' own projections are. The
next database takes the copy's stored schema with it, so the schema adoption after the
open retires the overlays the wiped database would have retired. A copy joined from
databases of two schemas when the older one adds a write, or taken into a database
that stores another schema or holds records, or rows derived from them, under none,
leaves that database's schema unreadable instead: adoption then resets it and keeps
every write, without their overlays. A copy that adds no write leaves the schema as
it is. An adoption that fails as a corrupt file wipes the same way, keeping the
queue, and its open tells the page one report for both databases, each loss once. The copy
is given up after three engines die reading the old database, three die taking the
copy in, or eight wipes in two minutes, and a database bound to another account
refuses it. Logout, an account switch, a mismatched identity and stale-database
cleanup remove the copy with the database it belongs to. `graphql_cache.schema_init`
reports a crossing as `cache.queue_outcome` (`kept`, `partial`, `unreadable`,
`abandoned`), with `cache.queue_kept` and `cache.queue_dropped`;
`graphql_cache.queue_read`, `recovery_wipe` and `queue_import` time its steps. The
engine tells pages the queue's state apart from the database's (`queue` beside
`openOutcome`): `reset` unless every queued write is still there under its ID, and
only then do pages drop a mutation in flight and settle pending writes as lost. A
native reset still drops the queue.

Both hosts use the same `Storage` implementation and compound entity keys.
Wasm futures are not `Send`, so the `Storage` trait's futures are bound by
`MaybeSend` (`crates/types/primitives/maybe_send`): `Send` on native targets, where Tauri drives
the engine directly from its multi-threaded runtime, and unbounded on wasm.

### 4.4 Data model

- **Record** = normalized entity: `key → { fields, embedded objects, links,
  staleness/lastWritten metadata }`.
- **Operation root** = `hash(query, variables) → root links + lastFetched +
  ttl`. Persisted → offline replay of previously-seen queries.
- **Dependency index** = record key → active operation ids (in-memory only)
  and record key → persisted operation hashes (disk, for GC).

### 4.5 urql exchange semantics

- On operation: read the cache and emit a full hit; partial/miss: forward.
  `cache-and-network` starts the cache read and network request concurrently,
  emitting a still-current cache hit as stale while the request is pending.
- On network result: publish foreground data before the ordered RPC `writeQuery`;
  normalization captures every record the
  response traverses and installs the active operation's dependencies in the
  same write. Complete responses register exact keys; uncertain responses are
  conservatively affected by every visible change until a later exact read or
  write. Persistence acknowledges a revision without replaying the response.
- Initial and affected cache reads share a version guard: a newer published
  result, cache read, teardown, or generation change supersedes an older read.
  A late affected read must not restore old message membership after a fresh
  thread response. Hosts with watched queries reconcile pending local edits
  against the new server snapshot after persistence, including hosts whose watch
  endpoint falls back to a full read.
- Hydration-only operations skip cache reads and active-operation registration.
  Client-only `@cacheOnly` fields are fetched and normalized but omitted from
  the result returned across the worker/Tauri boundary. The directive is
  stripped before network transport; remaining fields are projected directly
  from the validated response during the write, avoiding a denormalizing read.
- On teardown: unregister operation (unpins dependencies).
- Cross-context: engine broadcasts changed-keys; every context's exchange
  rereads its own affected active operations, preserving mounted live queries.

### 4.6 Coexistence with tanstack

The wasm cache is the source of truth for GraphQL-fetched data. Soup lists read
it through `createSoupLiveQuery`; no TanStack-level normalizer mirrors it.

## 5. Repo layout

```
crates/clients/            # members of the root cargo workspace
  cache_core/                  # pure engine, native tests (schema codegen in build.rs)
  cache_turso/                 # Turso Storage (browser OPFS + Tauri filesystem)
  turso_opfs/                  # browser OPFS adapter for Turso
  cache_wasm/                  # wasm-bindgen shell (web)
apps/web/tauri/graphql_cache_plugin/ # tauri commands + engine thread wrapping
                                     # cache-core over cache-turso. Lives in the
                                     # tauri workspace (not crates/clients): it
                                     # depends on the patched tauri fork pinned
                                     # there, path-deps back to crates/clients.
apps/web/src/lib/graphql-cache/ # JS glue
  host/                        # CacheHost interface + worker & tauri transports
  exchange/                    # urql normalizedCacheExchange
  solid/                       # createLiveQuery, the reactive document query
  worker/                      # SharedWorker entry + worker core
```

## 6. Phases

**Phase 0 — spike** *(closed)*
- Browser probe harness built; Chromium results in Appendix A. Its original
  IDB decision was later superseded by the Turso-over-OPFS architecture in
  §4.2. Safari/Firefox probe runs and the Tauri IPC benchmark were deliberately
  skipped.
- Wire protocol delivered in Phase 3 (`src/lib/graphql-cache/protocol.ts`).
- The probe harness (`spikes/graphql-cache-probe/`) and the soup payload
  measurement script (`scripts/measure-soup-payloads.ts`) were removed
  after the decisions landed — recover them from history (`jj`/git) if
  re-measurement is ever needed; the results live in Appendix A.

**Phase 1 — cache-core (native, no wasm)** *(done — `crates/local_cache/cache_core`)*
- Schema metadata codegen from `static_assets/schema.graphql`
  (`build.rs`; key policy derived via the presence-of-id convention, build
  fails on malformed shapes).
- Normalize/denormalize for the real `Soup` query shape, abstract types + fragment
  handling, alias-aware storage, canonical-args field keys.
- Dependency index, LRU hot tier, in-memory Storage impl, engine with
  batch-fetch read loop and changed-key/affected-ops write results.
- Deferred: nullability-based partial results (metadata already generated),
  byte-based LRU budgets, proptest round-trips, staleness metadata.

**Phase 2 — persistence** *(done — `cache-turso`)*
- Shared postcard record codec + `cache_namespace(scope)` embedding
  schema compatibility epoch + format version.
- Turso backend for both Tauri native filesystem storage and browser OPFS:
  WAL mode, batch transactions, and physical reset on incompatible storage;
  tested natively and in headless Chromium.
- Recovery browser fixtures require a matched production/test-hook WASM pair.
  Run `just build-cache-wasm-browser-production` from `apps/web` to rebuild both;
  a standalone Vite build reuses the generated artifacts. The fixture compares
  embedded `cacheBuildInfo()` metadata (package version, GraphQL schema hash,
  compatibility epoch, record format, and storage schema) before creating the
  fixture database and again before fault injection. This matched-build check
  is intentionally stricter than normal cache compatibility.
- Stale-version DB cleanup for the current scope (browser) is done; see §4.2.
  Deferred: cleanup of other scopes' databases (quarantined or rotated
  scopes), `scan_prefix`/`approx_size` for GC (hardening phase).

**Phase 3 — hosts + JS glue** *(done)*
- ~~`cache-wasm`~~: wasm-bindgen shell (async-mutex engine, string op-id
  interning `"{clientId}:{urqlKey}"`), browser-verified via
  wasm-bindgen-test. Build: `just build-cache-wasm` →
  `src/lib/graphql-cache/wasm/` (gitignored), ~460 KiB pre-gzip.
- ~~JS glue~~ (`apps/web/src/lib/graphql-cache/`, alias `@graphql-cache/*`):
  wire protocol (`protocol.ts`), `CacheWorkerCore` + SharedWorker entry,
  and `createWorkerCacheHost` implementing `CacheHost` (with a storage-free
  no-op host when SharedWorker is unavailable). The page↔coordinator and
  coordinator↔engine links run through Effect's browser Worker/WorkerRunner
  protocol; cache-specific routing, fencing, and validation stay above that
  transport. Type-checked; end-to-end browser exercise happens with the Phase
  4 exchange integration.
- ~~Tauri host~~ (`apps/web/tauri/graphql_cache_plugin`, in the *tauri*
  workspace — it needs the patched tauri fork pinned there; path-deps on
  `crates/clients/{cache-core,cache-turso}`): engine behind an async mutex
  on the tauri runtime (`Storage` futures are `MaybeSend` → `Send` native;
  Turso uses its synchronous native IO driver), commands mirroring the worker protocol
  registered app-level in `src-tauri` (bundle-updater pattern, no
  capability plumbing), changed ops broadcast to every webview via the
  `graphql-cache://ops-affected` event. One native engine per app process = SharedWorker topology: no Web
  Locks / BroadcastChannel machinery. DB at
  `{app_data_dir}/graphql-cache/cache.turso`.
  JS side: `createTauriCacheHost` (`host/tauri-host.ts`) — invoke-based
  RPC with the same read-only 10s timeout + Error-normalized rejections, event
  subscription filtered by clientId prefix; `isTauri()` selects it in
  `graphql-soup.ts`.

**Phase 4 — urql exchange, behind flag** *(done — needs manual smoke test)*
- `normalizedCacheExchange`
  (`src/lib/graphql-cache/exchange/`): async cache reads with a
  forward-queue re-injection (cache is off-thread, unlike graphcache's sync
  reads), all four request policies, push-driven re-execution downgraded to
  `cache-first`, write-through of network results, cache errors degrade to
  network. 8 vitest cases against a scripted fake host.
- Wired into `graphql-soup.ts` (then behind a since-removed override)
  (browser: worker host; Tauri: native host): lazily builds the cached
  client; `fetchGraphqlSoup` (now `fetchGraphqlSoupRecords`) uses
  `cache-and-network` (`.toPromise()` skips stale emissions → identical
  fresh semantics today) and falls back to a `cache-only` re-read on
  network errors → offline replay of previously-seen pages.
- Production build verified: worker chunks + `cache_wasm_bg.wasm` emitted
  as hashed assets (explicit `module_or_path` URL — vite copies the
  wasm-pack JS as an opaque asset, so its internal relative wasm URL had to
  be resolved at the caller).
- Exchange-level `entityResolvers` can synthesize one singular normalized
  entity relation from a field argument without persisting a link. The
  supported subset is intentionally data-only: `entityFromArgument` accepts
  a schema-generated concrete target typename and a non-list path ending in
  GraphQL `ID`. Arbitrary callbacks, scalar transforms, lists/pagination,
  partial results, and resolver writes are not supported. For extracted
  configuration, preserve field-specific checks with
  `satisfies EntityResolverConfig`; TypeScript `any`/assertions can bypass
  static checks, but malformed values are rejected during exchange
  construction and validated again by the Rust engine.
- **Manual smoke test pending**: dev-server run with the cache enabled,
  verify hit/miss + offline
  behavior in the browser.

**Phase 5 — write path & coexistence**
- `writeFragment`/`invalidate` from websocket handlers.

**Phase 6 — hardening**
- Eviction budgets, disk GC, telemetry (hit rate, tier sizes, read latency,
  re-execution counts), multi-tab soak tests, schema-change invalidation test.

## 7. Risks

- **Browser storage quirks** (OPFS capability differences, private mode, and
  storage eviction under pressure) — mitigated by the disposable-cache design
  and explicit owner/reset lifecycle (detect → discard → rebuild from network).
  Unsupported browsers use the storage-free no-op host. Tauri is unaffected
  because it uses native filesystem IO.
- **Pinned Turso dependency** — both hosts use the same storage engine, while
  the `IO` boundary isolates browser OPFS from native filesystem behavior.
- **RPC latency on hot paths** — reads are one round-trip to a worker/host;
  Chromium probe shows ≤1 ms for 64 KiB payloads. Batch reads per
  operation, not per record. Tauri IPC assumed adequate (benchmark skipped);
  revisit only if Phase 4 integration shows latency problems.
- **Two normalization layers during migration** — consistency hazard;
  mitigated by per-entity-type ownership rule (§4.6).
- **wasm dual-instantiation** (known loro pitfall) — single worker entry owns
  the module; never import the wasm package from page code.
- **Offline correctness** — staleness semantics must be explicit
  (`stale: true` emissions) so UI can indicate offline data.

## Appendix A — Phase 0 probe results

Harness: `spikes/graphql-cache-probe/` — removed after the §4.2 decision
landed; recover from history if needed.

### Chromium 149 (headless, Linux) — 2026-07-03

| Capability | Window | Dedicated worker | SharedWorker | Nested worker in SharedWorker |
|---|---|---|---|---|
| SharedWorker constructor | ✅ | — | — | — |
| Worker constructor (nested spawn) | — | ✅ | ❌ | — |
| OPFS root (getDirectory) | ✅ | ✅ | ✅ | — |
| createSyncAccessHandle (working) | ❌ (expected) | ✅ | ❌ | — (`Worker is not defined`) |
| Web Locks | ✅ | ✅ | ✅ | — |
| BroadcastChannel | ✅ | ✅ | ✅ | — |

Benchmarks (headless chromium on dev machine — order of magnitude only):

| Metric | Result |
|---|---|
| OPFS sync write 4 KiB | avg 2.0 ms, p50 1.0 ms, p95 5.3 ms (n=1000) |
| OPFS sync read 4 KiB (random) | avg 2.0 ms, p50 1.9 ms, p95 3.6 ms (n=1000) |
| OPFS flush after 1000 writes | 0.1 ms |
| IDB batched put ×1000 (≈1 KiB records, one txn) | 119 ms total |
| IDB individual get | avg 0.35 ms, p95 0.5 ms (n=1000) |
| IDB getAll ×1000 | 24 ms |
| postMessage RTT tiny (window↔dedicated) | avg 0.10 ms |
| postMessage RTT 64 KiB clone (window↔dedicated) | avg 0.85 ms, p95 3.0 ms |
| postMessage RTT 64 KiB clone (window↔shared) | avg 0.22 ms |

Takeaways:

1. **SharedWorker + OPFS is not viable on Chromium** (no sync handles in
   SharedWorker, no nested `Worker`).
2. **IDB point-reads (0.35 ms) beat OPFS sync 4 KiB reads (2 ms)** in this
   environment — sync-handle IO still pays a per-call cost.
3. RTT is a non-issue: ≤1 ms for 64 KiB payloads, well within the read
   budget.

These takeaways originally drove the IDB decision. The current §4.2 topology
requires SharedWorker for browser caching and deliberately falls back to no
cache when it is unavailable. Firefox/Safari probe runs and the Tauri IPC
benchmark were **skipped by decision**.

## 8. Live query API

### Choosing a reactive read

Use one default per data shape:

| Data shape | Default | Notes |
| --- | --- | --- |
| GraphQL document | `createLiveQuery` from `@graphql-cache/solid/create-live-query` | Cursor-paginated documents use `createUrqlInfiniteQuery` from `@app/lib/urql-solid`. |
| Soup list | `createSoupLiveQuery` | Feature code reads it through `useSoupItemsQuery`, which takes the GraphQL Soup input and adds grouping and entity mapping. An input the GraphQL filter compilers refuse has no other transport: the list shows its error state. One-shot reads (exports, previews) use `fetchGraphqlSoupPage` or `fetchGraphqlSoupEntities` from `lib/queries/soup/graphql/fetch-page.ts`, not the REST soup endpoints. |

A list the translator has no GraphQL form for shows an
`UntranslatableSoupListError` as its error state, and one error per reason is
reported with `surface: 'soup-list'`
(`lib/queries/soup/graphql/untranslatable.ts`; attribute
`soup.untranslatable.reason`). The reason holds fixed text only: no filter
value and no unrecognized literal key.

Without the cache, a committed GraphQL mutation reads every mounted query
again before it settles (`networkRevalidationExchange`), including one whose
only errors sit under its `effect` or `effects` fields (its caller still sees
the error; an HTTP 5xx does not count). A flat Soup list
or a project list reads its loaded pages again in cursor order, through the
`networkRevalidation` its pages carry (`createPagedNetworkRevalidation`), so a
moved page boundary neither repeats nor drops a row; a refetch already running
when the write commits is followed by another, and a page whose request is
still in flight is sent again, since urql joins a new read onto it. The write
counts as read once every page shows the network's answer to a request sent
after it committed (`readSince`): a page answering such a request with an
error fails it, unless the cache exchange kept the live view the error failed
over, and one whose request is still out is waited for. So is a cursor repair
the list is running, pausing for or about to start (`repairContinuations`): a
row a moved boundary pushed between two pages is on neither until it lands,
and a repair that failed leaves the write unread. A pagination reset can
cancel the owner's read, before it went out or after, and leave a page showing
an earlier answer, and a cache that comes back meanwhile answers the list with
rows from before the write; the owner then reads again, three reads at most,
and starts none once the exchange stops waiting for it, not even one already
queued behind an earlier refetch. The owner reads only while its list reads
the network (enabled, not paused), and a paused list's pages are left alone; a
list that stops during its read leaves the write unread
(`networkRevalidationIncomplete`), though it reads again as it resumes. Once
the list leaves a chain, a page key of it is
sent again for any reader still holding it. Each owner is also registered with
its client, because a list mounted while another list's request for the same
page is in flight never sends its own operation. The exchange records a
`graphql.mutation.network_revalidation` span, in the trace the write's caller
named, with the queries it sent, the lists it read, that stopped, failed or
were cut off at 15 s, and `revalidation.complete`; every query it sends, and every page a paged list
sends before the exchange stops waiting at 15 s, joins that span for that send
only, and a page sent later joins nothing. Other paged queries, grouped Soup lists included,
are sent again page by page. A write whose response was lost (a network error)
may still have committed, so its queries are read again in the background,
without holding back its error. Mail archive and read-state writes add no
refresh of their own. Notification status writes and renames add none when
`networkRevalidated(result)` says every read succeeded; when
`networkRevalidationIncomplete(result)` says one failed, stopped or timed out, they
read every mounted Soup list again through its own refresh
(`refreshActiveGraphqlSoupQueries`, which starts after any read of the list
already in flight), with their other readers, in the background, so the write
settles at once. Those reads start their own traces, since the refresh
coalesces callers; the write's span records `revalidation.fallback`. Other writes read mounted Soup lists again
(`refreshActiveGraphqlSoupQueries`), and so do agent-session metadata events
(`agent-session/list-sync.ts`), which otherwise only read the session's row
into the cache. A row read while the engine is still opening is written only
once it opens, in line with lists that loaded meanwhile, so list-sync reads the
row again after the host's `whenReady()` (`isReady()` says whether it is
open, and is false while the host is `paused`, when writes are refused); a host
without them is always ready, and a retired host
(`createRetirableCacheHost` after `dispose()`) is never ready, so nothing
reads into it. The reread runs after its pass, so
later events never wait for the engine, and gives up after 60 s. A list that never shows, filters or sorts
by unread state (the Quick Access and menu feeds) passes
`ignoresNotifications: true`. Such a list reads
its rows with `SoupPreviewPage` (the `preview` projection), so the server does
not look up notifications for rows it never shows.

A list's `staleTime` works as it does in TanStack: within `staleTime` of the
last network answer this client gave to the same query (projection and first
page), a list that mounts again reads with `cache-first` instead of
`cache-and-network`, decided once, when the list first starts to fetch (`soup/graphql/network-freshness.ts`), so menus and
pickers that open often don't read the server each time. Writes, Soup updates
and `refreshActiveGraphqlSoupQueries` still update it while it is mounted, and
a write (any `refreshActiveGraphqlSoupQueries` or Soup revalidation call)
forgets every recorded answer, as invalidating the REST lists marked them
stale, so a list that mounts after it reads the server again. So does the cache
serving again after an outage, since it stored none of the answers given
meanwhile. A
`graphqlCacheFirstEntities` lookup reads the cache only with a sort the cache
can order (`created_at` or `updated_at`, and `viewed_updated` for CRM-only
lists, `isLocallySortable`); any other sort goes to the network.

CRM-only flat lists (Quick Access companies and contacts, the People tab)
compile locally (`item_filter_index` `crm.rs`), so a CRM create whose answer
carries the new record enters them from the cache with no Soup read. A create
reads again only the lists outside the cache that can show the record
(`crmCreateQueryFilter`: REST and grouped pages, contact search for a contact,
company search for a company), never Recently viewed. Contact lists compile only
by latest interaction, first: the server lists one contact per email, and only
in that order does the kept contact precede the ones it hides, which
`materializeReconciledSoup` then drops. The server drops them before its limit
and the index after, so a window that dropped one from a full index page, while
the server has more, is not maintained and writes read it again; so does editing
a contact's email or company, which can change which contact an email keeps. A
complete first page of a CRM-only list, Soup or Quick Access's preview page,
marks dirty the cached records it left out of its range
(`soup_filter_cache_adapter` `crm.rs`), as a Mail first page does, so stale
visibility leaves the window. A contact that sorts after a listed one with its
email stays: it is hidden behind that one, not gone. Opening a company or
contact stamps its cached `viewedAt`, with the time the view was sent, once the
server has recorded it (`stampCachedCrmView`), and fences list reads sent
before it. Grouped CRM lists (the
Companies stage board) still read again: grouped reconciliation admits no new
members. Hiding or restoring a company or contact is written to the cache, a
company's state to all its contacts as on the server; a restore also reads every
matching list again, since the cache may lack the restored records and cannot
tell whether a restored contact's company still hides it, and a hide reads contact
lists again, since another contact with a hidden one's email may take its place.
Like every maintained list, a CRM window keeps the rows already loaded beside
new ones (`reconcile_predicate_baseline`), so after creates it can hold up to
one page limit more rows than a server page.

The `notified_at` and `touched_by_me` feeds are sorted by the server, so the
cache cannot add a row to them. A new-notification push, and the viewer's own
create (`refetchSoupEntity` with `ownTouch`), instead insert the entity at the
top of each mounted flat feed of that sort that does not hold it and can show
it (`soup/graphql/feed-inserts.ts`): the entity is read once by id into the
cache, or found there, and never by reading a feed again. A cached row found
for a notification must list that notification: the cache does not link a new
notification into its entity's row, so a row from a push built before the
notification (a new channel arrives so) lacks it, and Signal, which shows a
row by its notifications, would hide it; it is read by id instead. An insert keeps only
the row's key and the lists that lacked it, each under the input it showed (a
Home tab, a Drive location), which alone shows the row and ends the insert;
each list reads the row live through the cache against its own filters for the
row's kind alone (`feed-insert-rows.ts`, `soupFiltersForKind`), so a rename
shows, a row that is deleted, marked done or outside the list's facets goes,
and a list that mixes kinds (Home's Signal and Noise) shows a new document or
channel even though the cache cannot evaluate its calendar events. A list that
cannot show the row's kind, or whose filters for it the cache cannot evaluate,
takes no insert, and a row of a kind no list can take is not read. That is all
a list decides before the read: whether the row matches it, and its own
`insertFilter` or `itemFilter`, are decided on the row once read, so a list
that rejects the row can still have it read. A cache busy as the page loads can
fail or time out these questions: a list it could not answer for takes the
insert, its live read of the row deciding, and a row the cache could not read
is read by id from the server (an own create reads its lists again instead,
and a paused cache, which could not show it, reads nothing).
A list that mounts after the insert misses only that insert; a grouped list
shows the row from its next page.
An insert ends for a list once that list fetches a first page that lists
the row, or one whose request left at least 30 seconds after the insert
(`requestedAt` in the exchange's result metadata, `FEED_INSERT_GRACE_MS`); that
page then decides whether the list shows the row. A page requested before the
insert, or sooner after it, can come from a replica that lacks the row (a
list's load-time read, a revalidation as the page loads), and keeps it; a
later page that lacks the row records `soup.feed_insert.unlisted`. An insert no
page ends expires after an hour, at most 50 are kept, and all are dropped at
sign-in and sign-out. An own create that inserts reads again only the
`touched_by_me` lists it cannot reach, and also the lists it would reach when
the row's read fails or finds nothing; a notified feed is never read again for
an insert. The server lists a
notified entity while the viewer holds a notification about it that is not
deleted, in any state. The cache evaluates a list's filters but not the sort,
so a notification marked seen or done elsewhere drops an inserted row only
from a list whose filters leave it out (one excluding done rows, as Home's
Signal does, or naming other notification states), and a deleted
notification (a `GraphqlCacheDeletion` of the
`GraphqlNotification`) leaves the row, as it leaves the rows the list's pages
listed, until the list's next page. An own create that cannot
insert (an entity kind with no by-id read, no cache host, or a server that
cannot answer the cache's projection) reads every mounted list again as before.

A write whose answer carries no Soup row (company renames,
domain and email sync edits, pipeline imports) reads again the mounted lists that
can show it, narrowed by `where` (`features/crm/queries/list-refresh.ts`). A
chat rename from another client reaches maintained lists through Soup updates,
so it reads again only the lists the cache does not maintain
(`unmaintainedOnly`; every list when the cache is off).

`createLiveQuery` is a document-first wrapper over `createUrqlQuery`: the
document and variables are arguments, other options pass through, and the result
and live projection path are the same. Existing `createUrqlQuery` call sites are
already live and need no migration; new single-document reads use
`createLiveQuery`. Soup's maintained-view binding and keyed row projection are
internal to `src/lib/queries/soup/`, not general query APIs.

### Usage

Use a generated document and reactive variables. The normal urql provider can
supply the client; pass `client` when using a service-specific client.

```ts
const accountQuery = createLiveQuery(
  MailAccountsDocument,
  () => ({}),
  () => ({ client: getGraphqlSoupClient(), requestPolicy: 'cache-and-network' })
);

// Access inside a reactive computation or JSX; don't destructure store fields.
const accounts = () => accountQuery.data?.user.emailLinks ?? [];
```

`undefined` variables pause a query. Changing variables creates a separate cache
identity. `refetch`, request policies, loading/error state and selection functions
retain the existing urql-solid contract. Existing `createUrqlQuery` and
`createUrqlInfiniteQuery` consumers use the same live projection path without
being rewritten; every loaded infinite-query page stays subscribed. A failed
refetch reports its error but leaves mounted live data as it was: its partial
nulls are neither persisted nor reconciled into the objects readers hold.

Mutation predictions are keyed by mutation field and registered once per field,
alongside domain query definitions. A representative generated document names
the field, types its arguments through the document's variables, and types the
predicted value through its selection:

```ts
optimisticResolver(MarkEmailThreadSeenDocument, ({ input }) => ({
  __typename: 'GraphqlSoupEmailThread',
  id: input.threadId,
  isRead: true,
}));

// Any caller can then execute the ordinary generated mutation, or any other
// document that selects markEmailThreadSeen.
await client.mutation(MarkEmailThreadSeenDocument, {
  input: { threadId },
}).toPromise();
```

The representative must pass every field argument as a same-named variable, so
its variables and the field's arguments coincide. For each mutation without an
explicit optimistic context, the exchange evaluates every root field's arguments
against the operation's variables (substituting variables and applying variable
defaults) and places the resolver's value under that document's response key.
Predictions are all or nothing: if any root field has no resolver, carries a
directive such as `@include` or `@skip`, or its resolver returns `undefined`, the
operation is sent without a prediction. Registering two resolvers for one field
is an error.

Cache-core normalizes the prediction through the executing document's selection.
Fields that document does not select are ignored, and selected fields missing
from the prediction keep their cached values on existing entities. Nested
response keys come from the representative, so a document that selects a field
under a different alias does not receive that field's predicted value.

Email sends use the independent email working-copy database and fetch-only
GraphQL client. The cache queue holds draft autosaves and ordinary mutations;
it does not persist, dispatch, or cancel sends. The email dispatcher owns send
leases and recovery, including when no composer is mounted.

The durable optimistic queue owns ordering, retries, commit and rollback. The
query author supplies no optimistic callbacks, result traversal or cache writes.
Both the list and a detail query for that thread observe the same effective
value. Changes to `isRead` preserve row objects and do not notify subscribers to
unrelated fields.

### Adoption and mutation coverage

Mounted project details, project identity chips, and agent-session mentions use
this live path as well. Project identity reads are cache-first; the shared
`GraphqlUser.visibleInitiative` entity resolver lets them reuse complete authorized
project records loaded by Soup or detail queries, without fetching on row remount.
Missing fields still require an authorized network read. Detail reads retain
cache-and-network behavior, and identity reads retain explicit permission
revalidation. A missing or hidden project reads as `null`, and a stored null
outranks the project's record when it arrives later (a project shared with
the viewer again), so project reads show a cached null only after the server
has confirmed it during that read. Mention lookups share stable batches: adding another visible item
does not clear an existing item's data or restart its request.
Project creation links the complete server-normalized record to its detail query,
including when the user root is not cached yet. Async creation stops publishing
after viewer changes, cache replacement, or storage reset.
Task project assignments use the standard Project entity property and its
optimistic property mutation; the former task-to-project reference query and
separate assignment mutations no longer exist. Task creation includes that
property in its ordinary create request. Project descriptions use the project's
collaborative surface, provisioned by an authoritative ensure mutation.

Permissions and server-owned membership revalidate only through the activity
registry: activity pushes, Soup websocket connects and reconnects, and the app's
own project writes. Projects have no polling or focus refetch, so an access
change reaches an open project with the next of those or a reopen. Project
denials are scoped to the client, viewer, project, and operation, surviving row
remounts until a fresh authorized network response succeeds. Recovery requests capture the current denial version;
older responses and cache updates cannot clear a newer denial. A rejected
previous-viewer cache hit triggers one immediate network recovery per activation.
Disabled reads and results for another viewer are not exposed. Other query
consumers retain mount-local denial state. Mentions also refresh on session rename,
deletion, metadata updates, and reconnect when the normalized cache is unavailable.
Invalidations arriving during a refresh cause a trailing authorized read instead
of being discarded; simultaneous refresh requests share one read.

CRM member-access changes are rare session transitions. One primary
`/crm/member-access` read runs on boot, focus and reconnect. A changed
`x-macro-crm-access` response hint or a CRM 403 triggers that read in the
background. Ordinary requests, subscription frames and local cache reads never
wait for permission proof. There are no GraphQL-field or REST-route admission
classifiers.

Startup installs the cache host before request producers but initializes it in
the background. The host's phase deadlines bound initialization and retain its
classified failure and queue-recovery paths. No outer owner timer interrupts
worker retries or converts them into permanent failures. Root and first render
never await the owner or permission HTTP. A synchronous
profile-local mirror supplies account, policy and generation as hints; missing
or unreadable hints stamp an explicit nonmatching UUID. Same-account/same-policy
observations correct future write stamps without retiring in-memory responses.
Copied writes keep their original stamp and recover their own query if rejected.
Subscriptions restart with the baseline stamp without replaying old-source frames.

A missing mirror with a first non-denied owner initializes the baseline while
preserving query observers, rows, open menus and persisted snapshots, including
legacy upgrades. TanStack keeps its active reads without cancelling or refetching;
urql rereads only rejected copied writes in the background, keeping visible rows.
These reads use the exchange's network dispatch directly: a queued cache reread
cannot replace or suppress recovery. Only the still-mounted latest response can
recover, and an already pending network request prevents a duplicate. A newer
operation stamp from a cache-only miss does not establish successful persistence.
Denied or incomplete owners and known account/policy mismatches still retire copied
content.
Actual account replacement retains the full session fence.
First allowed/team-less proofs, first account binding without a policy, and
unchanged ready boot/focus proofs without failed cleanup do not advance the owner
generation or refetch. Unchanged proofs still retry failed local cleanup.

On web, a ready allowed mirror can open CRM UI before storage. With no mirror or
owner snapshot, a short UI-only proof runs in parallel with initialization and
may also open CRM. Login/host changes and owner observations fence its completion;
denial, unfinished cleanup and mismatching accounts override it. Only a separate
proof dispatched after reading the owner generation can commit durable policy.
This successful missing-mirror launch makes two permission reads, versus one on
a normal returning launch with a valid mirror. Native uses neither early UI
path: CRM email lists can restore independently from native Soup persistence
before the owner finishes interrupted cleanup. A ready allowed local owner still opens
native CRM without waiting for a network proof.

A proven denial or change away from a known team clears every cached record and derived table in
one durable transaction with the new ready policy and generation. Identity
metadata and queued commands survive; copied overlays retire without decoding
queued request or normalized-update blobs. A definite rollback leaves the prior cache and authority intact. An uncertain
COMMIT or durable WAL flush outcome requires storage recovery. Legacy incomplete markers from selective retirement
finish through this clear before cached content is returned. Initial allowed or
team-less proofs preserve offline data and the existing generation. A same-team
regrant keeps data fetched while denied; an unchanged ready policy needs no owner
transition. Client snapshots may still need cleanup after an earlier failure.

Every request and subscription source captures one owner-issued generation.
The TS exchange and response observer discard older query results and frames;
active queries refetch after transition. Cache writes compare that generation
under the native owner lock or browser worker, so a delayed write from another
window cannot restore retired content. Reads need no proof or readiness token.
This fence supplements the existing account-switch wipe and queue lease fence.

Retirement preserves authored commands, UUIDs, leases, retry state, identity
bindings and draft recovery metadata. In-flight mutations retain their actual
server outcome. A stale queued commit atomically settles canonical identities
and removes its queue entry without publishing copied content, projections or
link recipes, then revalidates active queries. The draft journal sees the full
server result before content is discarded. A confirmed local settlement retry
keeps its original generation; a new HTTP attempt captures the current one.

Task dependency optimism persists an optional `TaskDependencyRecipe` containing
the edited task ID and authored add/remove IDs or a Status assignment. Legacy
full-set recipes remain decodable. Both hosts register the Soup task adapter
through cache-core's generic demand-driven replay hook; the generic engine has
no task UUIDs, GraphQL field paths, typenames, or display names. The adapter
replays against committed records plus surviving earlier layers before ordinary
normalization. Teammate links survive delta rebase, rejection, and engine reload.
Completed and Canceled prerequisites resolve blockers. An uncached task root
never creates reciprocal records; canonical visibility keeps private facts opaque.

Replay preserves the authored property assignment ID so record-rooted parent
links and canonical identity bindings address the same normalized record.
`UpsertByField` prefers its declared assignment ID among response records;
only an absent ID requires unique-definition discovery. The task adapter opts
its own mutation into missing-parent repair without inventing cached data;
generic explicit record-rooted patches retain strict missing-parent rejection.
Durable patches remain available for later hydration and targeted settlement repair.

Generation retirement removes task recipes alongside copied optimism, while
preserving authored commands, identity bindings, client metadata and fresh
query revalidations. Stale-generation enqueue drops the recipe immediately;
stale settlement consumes the command without restoring its task neighborhood.
`cache-core/tests/task_dependency_optimistic.rs` exercises these paths through
the real engine, including reload, rejection and canonical assignment IDs.

Initial access stays pending until proof succeeds. Network failures and stale
proof generations retry once; network retries wait 250 ms and use a 3-second
second deadline instead of 15 seconds. Terminal failures and timeouts do not
retry. Exhausted initial verification shows the existing retry state and retries
on reconnect. Transient failure preserves a previously proven UI state.

Coordinator protocol 18 and the native current/transition commands are required
for this bundle. An offline or idle device can display cached CRM content until
its next server signal, including a boot proof after a revocation while closed;
already-rendered content remains until rerender. There is no offline TTL.
Queue inspection on this native build omits copied optimistic data for legacy
queued drafts, so an older OTA bundle cannot recover that data during rollback;
authored variables and current-bundle draft recovery metadata remain intact.

[Mutation coverage](../src/lib/queries/mutation-coverage.test.ts) enumerates all
64 mutation documents and fails when a document has no declared strategy.
Because predictions are keyed by mutation field, it also checks that local
resolver documents select only resolved fields, and that any other document
reaching a field resolver is a listed exception the resolver declines.
RenameDatabase and RenameForm call `renameEntities` and so reach its resolver,
which declines database and form entities; they stay authoritative, and the test
proves they receive no prediction. Each representative document must declare
every schema argument of its field with the schema's type:

| Strategy | Operations |
| --- | --- |
| Local resolver (12) | MarkEmailThreadSeen, MarkEmailThreadUnread, SetEmailThreadArchived, SetEmailThreadsArchived, UpdateNotifications, RenameEntities, MoveEntities, UpdateInitiative, DeleteEntityProperty, UpdatePropertyOption, DeletePropertyOption, DeletePropertyDefinition |
| Existing domain optimistic recipe (21) | SavedViewAppearanceCacheWrite, SaveEmailDraft, DeleteEmailDraft, SendEmailMessage, CancelEmailSend, SetFavorite, ReorderFavorites, SetEntityProperty, UpdateEntityPropertyOptions, CreateCalendarEvent, UpdateCalendarEvent, DeleteCalendarEvent, RespondToCalendarEvent, InviteCalendarEventGuests, MarkWorkFeedItemsDone, MarkNotificationInboxRowsDone, ClearNotificationInbox, MarkNotificationInboxNotificationDone, MarkNotificationInboxRowsSeen, UndoNotificationInboxClear, AddPropertyOption |
| Authoritative outcome (19) | CreateSavedView, UpdateSavedView, DeleteSavedView, ReorderSavedViews, CreateInitiative, DeleteInitiative, EnsureInitiativeDescriptionSurface, RenameDatabase, TrashDatabase, RenameForm, TrashForm, RecordChannelActivity, UpdateNotificationsForEntity, UndoWorkFeedItemsDone, UndoNotificationInboxRowsDone, CreatePropertyDefinition, EnsureTagSet, PromoteTag, MergeTag |
| Authoritative entity mutation (5) | UpdateEntitySharePolicies, TrashEntities, RestoreEntities, DeleteEntitiesPermanently, DuplicateEntities |
| Inactive (1) | SetEntityFavorite |

The project resolver predicts names and members; sharing waits for the server.
Notification optimism predicts MARK_DONE; conditional seen/reopen transitions
remain authoritative. Renames patch both displayName and the selected source-name
alias. Moves predict the destination folder (`projectId`, or `parentId` for a
project), which folder lists filter on locally; a batch that moves a database or
form waits for the server. Property removal unlinks only the assignment from its parent, retaining a
rollbackable link until the server confirms deletion.
Property catalog option edits and deletes, and definition deletes, are predicted.
A new option is created under an id the client mints and sends; the server
answers a replay of that id with the option it made, so the id is final. It
shows at once in the cached option and tag-set lists, and through the
definition's record in every cached list holding that definition. The add
resolves only once the server has it (a queued add waits for its commit), so a
caller never applies an option id to an entity that the server could still
refuse. Once the server has an add, or an option's new value or order, the
mounted lists holding that definition's options reload: the server orders
options of equal display order by value under the database's collation, which
the cache cannot reproduce. Creating a definition, provisioning a tag set, and
sharing or replacing a tag wait for the server, then reload the mounted catalog lists they can
change (`lib/queries/properties/catalog`). A write the server answers waits
while the app is offline, as TanStack paused it, and is dropped if another
login took over the page meanwhile.

Server-generated identities, per-task permission outcomes, and exact notification
IDs used by undo are not fabricated. A queued acknowledgement is not a completed
server response. GraphQL renames keep optimism in the normalized layer; remaining
legacy readers revalidate on final settlement instead of retaining independent
optimistic writes that cannot roll back after an offline queue returns.

```ts
// Names, members, and property removal require no caller-owned cache writes.
await client.mutation(UpdateInitiativeDocument, {
  initiativeId: projectId,
  input: { name: 'Launch', memberIds: [] },
}).toPromise();

await client.mutation(DeleteEntityPropertyDocument, {
  entityType: 'DOCUMENT', entityId: taskId, entityPropertyId: assignmentId,
}).toPromise();
```

### Projection contract

Cache-core compiles response paths while reading normalized records. Bindings
understand response aliases, argument-qualified fields, concrete fragment types,
variable defaults and `@include`/`@skip`. Identity aliases are supported, and
bindings follow list compaction when tombstoned items are omitted. A
subscription retains its bindings and the last response it was sent; both count
toward the bound on count and estimated retained bytes.

Subsequent reads carry the last accepted engine revision. For scalar, scalar-list
and opaque-scalar changes, the engine reads only changed dependency records and
returns response-path patches. Relationships, embedded-object edits, list
membership and order, tombstones, invalidation and journal gaps re-read the
query, rebuild its bindings and diff the result against the retained response.
Diffs only target paths present in the previous response: an object whose key
set changed (another fragment type) or a list whose length or item identities
(`id`, `__typename`) changed is replaced at its own path. A new root, or
replacements larger than half of the response (such as a compacted page),
return the complete result instead: such a patch would carry nearly as much
and cost the engine a copy of every replaced value. Eviction and cursor
mismatch also return a complete result. The JS adapter preserves
immutable urql snapshots and applies those paths in one Solid batch. Query
teardown and account/engine reset discard the corresponding retained state.
Unknown directives, schema drift and incomplete cached results follow the
query's normal network policy; `cache-only` never starts a network request.

### Collection semantics and limits

The generic projection reflects cached GraphQL results. It does not infer server
resolver logic, authorization, aggregates, full-text ranking, or whether an entity
belongs in an arbitrary filtered/paginated list. Such changes need a declared
domain collection policy or server revalidation. A Soup page read as a plain
document would retain its server-provided membership, which is why Soup lists
use `createSoupLiveQuery`: it adds Soup's local membership, ordering, pagination
and Mail policy through its predicate adapter. That policy remains outside
generic cache-core.

Supported Soup predicates can read indexed matches before a server response,
using an empty baseline. `useSoupItemsQuery.cacheStatus` reports local
predicate readiness separately from network loading; `ready` does not prove
complete server membership. `fetchError` retains background failures even when
the display-oriented `error` keeps cached results quiet. Explicit entity lookups
pass typed identities through `graphqlCacheFirstEntities`. The single Soup owner
keeps the full-identity cache predicate separate from a stable missing-entity
network request, including pagination and retries. Identity includes entity type,
so equal IDs in different entity types remain independent. Channel lookups use
`queries/channel/by-ids` for channel identities, batching, and bounded unread
refreshes. Soup exposes generic revalidation descriptors rather than registering
channel notification readers. Consumers receive rows and unresolved IDs without
coordinating query lifetimes.

A by-ID read has no server input until the cache says which records it lacks,
so it waits; nothing builds a page without an input. Server pages come from a
read chain (its first input, whether it reads directly, and the cache
generation that decided it) that fixes the variables of every page, so a cache
reset, owner handoff or changed request starts a new chain from its own first
page instead of leaving a page without input or continuing an old cursor. A
next page asked for outside a loaded chain is skipped (`waiting`,
`no-next-page`, `unbuildable`), never an error. The policy lives in
`queries/cache-read-policy.ts`; the by-ID chain decisions in
`soup/graphql/by-id-read.ts`. After one second of visible time without the
cache's answer (`CACHE_READ_DEADLINE_MS` in `queries/cache-read.ts`; hidden
time does not count), the read sends its whole request through the fetch-only
client beside the cache path. That request admits nothing to the cache: it
would queue behind the owner it bypassed. If the cache answers first the direct
read is dropped (`cache-won`); a cache that fails or can't be reached decides
nothing, so the direct read keeps running. A by-ID read shows one source's
whole answer at a time, never a mix of the two. If the direct read answers
first its pages show, and stay through cache resets and owner changes, until the
current cache generation answers, the scope changes or the login changes. The
cache's answer then replaces them whole (`createByIdRead`, `followCache`): the
read moves to the cache's own chain, and the records that answer has no row for
(rows the cache keeps only from older membership evidence do not count) are
read through the cache client by the missing-entity path above, which shows
them when the server answers, while the cache writes them. Until then those
records are missing from the list. The direct pages and the cache's rows never
show together, also within the update that moves the read from one chain to
the other. A record whose direct copy is newer than the cache's shows the
cache's copy until the cache hears of the change. A cache that fails or can't
be reached never replaces a landed read. After the switch, a cache reset or
owner change waits for the new cache again, and its deadline starts a new
direct read. A direct read that has not answered after 30 s of visible time
(`DIRECT_READ_DEADLINE_MS`) is ended and counts as failed (`timed-out`). If it
fails the read waits for the cache's answer, which the host bounds at ten
seconds; a cache failure after it then reads the records through the cache
path. A new login ends a direct read; only one still in flight counts as
`account-changed`. An explicit `refresh()` on a by-ID read waits for the
server's answer: when a reset replaces the chain it was reading, a pagination
reset cancels it (also while it waits behind a Load More), or the reader moves
to another scope, it reads again, at most three reads, then fails; it returns
once the read ends, and waits again for a reader that stops and resumes, which
sends its pages at once. A chain's refresh answers only once each page the
read holds shows a whole answer, in any order, to a request sent after the
refresh was asked for and after its own refetch began (`refetchFrom`), and
again only after a stop, which cancels every request in flight (on the cache
path a reread that a write caused is no answer). A refetch it waited for, such
as another write's reread, goes out after it was asked, but its pages can be
ones the refresh's own read then moves away from (a first page that now leads
to another cursor, whose page answers nothing), so only the refresh's own run
counts. A page fetched apart to replace one counts among the query's sends
while it is out, kept or not. Every observer send carries a number from one page-wide counter
(`urql-solid/send-order.ts`), which urql keeps on the operation of each of
its results, so the refresh tells its own answers from those to a request
already out: urql hands every result of a query to all of its readers, so a
request another reader of the same key sent earlier answers this one too,
and settles its refetch, which is then `unanswered`. Each page counts the
answer it shows now: such an earlier answer arriving after the refresh's own
replaces it on the page, and takes that page's answer away, also when it
carries errors with its rows, since the page shows those rows and the answer
is not whole. One case misses this: an earlier answer the revalidation
exchange drops, because it answers a send older than the key's latest, has
already been applied to the key's shared live view by the cache exchange, so
the page shows its rows and keeps the newer answer. A network reply with
errors that the cache exchange does not apply, because the page already shows
a view it keeps through a failed reply (`keepsLiveQueryView`), changes
nothing, and so do a reply with neither data nor an error and urql's replay
of the answer a page shows, which it marks stale while another request of the
same query is out. One part of a streamed reply, another request's rows
marked stale, or the cache's rows, also under the order of the request whose
answer the page shows (a re-executed operation keeps it), leave the page no
answer, also when that request ends without the rest. A page counts by its position and
its cursor: a page the refresh's own first page moved to another cursor is
replaced, and what the old page is handed before the replacement takes its
place is not the replacement's answer. A
fully cached lookup's refresh reads its records through the cache and ends
with that request. A reader that stops and stays stopped, or now reads
nothing (no input, which leaves it disabled), returns `unanswered`, as does a
refresh whose request ends without the whole answer to every page (it
settles on the pages it kept). A strict `refreshActiveGraphqlSoupQueries` does not
count `unanswered` as refreshed: if the reader still reads, or reads again, by
the end of the pass, the pass fails and a deletion guard reads again rather
than releasing its keys; one still stopped then is not waited for. A direct
read's requests stay out of mutation revalidation (`skipNetworkRevalidation`),
and their answers always reach the read without settling a write's wait for a
tracked send of the same query: a write made while its pages show appears once
the cache's answer replaces them. Only the tracked send the write waits for
settles it, also when it answers after such a send took its key, and when the
cache came back while it waited: an older answer of the key is no answer to
it. A later tracked send of the key takes the wait over, and the cache can
answer that send: once the cache is back, a cache-first read of an unpaged
query settles the write on the cache's rows while its network reread is still
out. The base does the same; tightening it is a follow-up. A cache host that
is present but disabled never answers, so there the list's revalidation owner,
registered with the cached client, still reads its pages again after a write.
Each tab counts
these outcomes unsampled and sends them as `graphql_cache.read.summary` (reads
by surface, source, skip reason and wait bucket) on the first outcome five
minutes after the last summary and whenever the page is hidden. The routed
flow's span carries the read's source, its visible wait
(`cache_read.waited_ms`, which the buckets count) and its time to the answer
with hidden time included (`cache_read.elapsed_ms`). Each direct read has its
own `cache_read.direct` span, a child of the flow while it loads and a trace of
its own after: its requests run in it while it is in flight (a later refresh or
page starts its own), it holds an event when it starts, fails, times out, loses
to the cache or is ended by a login change, and it ends with
`cache_read.direct_outcome`, which alone records that it landed or was dropped.
The summary also counts the landed reads the cache's answer replaced
(`direct.replaced`).

Four refresh cases are left open. An affected cache reread that starts after a
network result is published and before that operation's own write lands reads
rows from before the write: the engine leaves the origin out of a write's
affected operations (`engine.rs`), and the read a watching host makes once the
write lands replaces the view only while it still shows the network result
(`normalized-cache-exchange.ts`), so the reread's rows stay. A page leaves its
count unchanged on such a reread, so a refresh whose write changes the page
still answers. The fix is for the exchange to hold an operation's affected
rereads until its own write lands. An older reply that reaches a reader after
its refresh answered (another reader's earlier request of the key, or one
batch of a strict `refreshActiveGraphqlSoupQueries` pass answering while
another is out) shows its older rows, though the reader was already counted;
a deletion guard protects only until it releases. Closing it needs pages, and
the shared live view, to drop answers older than the one they show. A
refresh holds for as long as a retired first page hangs, as the infinite
query's own refetch awaits its first page with no deadline. A streamed reply
(`@defer`, `@stream`) counts as whole only on the part urql's parser marks
final (`hasNext: false`); incremental delivery is outside the cache's
contract, and the refresh does not check the parts itself.

Calendar viewports follow the same policy (`calendar/graphql/viewport.ts`). A
cache that refuses the read, fails, or cannot be brought forward reads the
server at once; a cache path still running after the deadline starts a direct
read beside it, and a cache answer aborts that read. A direct read fails after
`DIRECT_READ_DEADLINE_MS` of visible time; one that fails waits up to ten more
visible seconds for the cache path (the host's request bound, which does not
cover the path's coverage commits and write acknowledgements), so offline a
week the cache answers in that time still shows. Until the host answers its
first calendar read, concurrent viewports share one startup read bounded by the
same deadline: a viewport past it reads directly with reason `not-ready`; if
that read fails, it waits the same ten seconds for the starting host to answer
its own range. The first read's own failure or `unsupported` answer reaches
every viewport waiting on it. A cancelled viewport stops waiting at once and
records no outcome. A direct calendar read, and every viewport read on a host
without calendar ranges or with the flag off, asks the server's GraphQL
`CalendarOccurrences` through the fetch-only client (`fetchUncached`), which
writes nothing to the cache; spans call that path `direct`. A viewport read
while calendars do not read the cache fails after `DIRECT_READ_DEADLINE_MS`
too. The account fence
is the query key, which carries the user. Outcomes go to the same summary
under surface `calendar`, with the reason a read went direct.

A predicate that still trails the observed cache revision after three consecutive
reads reports a cache error instead of holding initial hydration indefinitely.
The existing missing-record hydration path can then fetch unresolved identities.
Already-resolved rows remain visible without a forced full-identity refresh;
a later cache change retries the predicate and replaces its membership on success.
Explicit refreshes still use the existing query refresh path. Recovery does not
depend on the selected projection or add a second row/removal store.
A change received during the final stale read is deferred to a new task rather
than lost or retried indefinitely in the same microtask chain. Revision and
generation checks continue to govern which local or network snapshot is shown;
there is no separate recovery authority.

Deletion markers use the same `typename:id` identity through pending mutations,
retention, display filtering, and restore confirmation. Deleting or restoring a
document must not hide or restore an unrelated channel with the same ID. The
deletion flow also scopes search side-cache removals to the entity type,
including partial-failure rollback.

Mail list pages carry same-query server membership in the existing `baseline`
field. The Mail adapter reconciles only baseline rows outside the indexed window,
retaining unknown rows and rejecting confirmed nonmembers. Known read, archive,
and signal flags can disprove an incomplete row's membership through the compiled
predicate; missing facts never prove a new match. Optimistic and committed flags
are read from the same engine revision as the page.

Fallbacks preserve the server's query-dependent preview fields while selecting
live flags independently of canonical preview hydration. Lists with retained rows,
or older native hosts without `retainedKeys`, remain eligible for mutation-driven
server revalidation. Indexed cursors do not move to retained rows; continuation
publishes an ordered through-read of the union instead of appending across them.
New server membership triggers evaluation even when the local list is already
longer. A baseline beyond the 5,000-row cap discards the local projection and uses
the live server list; indexed rows do not count against that baseline cap.

Grouped Soup uses `graphql/create-grouped-soup-live-query.ts` to own the initial
request and every loaded per-bin continuation. With maintained cache queries and
a supported filter plus created/updated sort, their combined server membership
is the baseline for the same predicate adapter used by flat Soup. Selected
normalized rows then derive date, project and property memberships (including
multi-value and scoped property joins); entity-type bins retain their invariant
server keys. Missing grouping evidence or an unrecognized grouping field retains
the old membership. When local selection is
incomplete, display fields come from current merged server pages before falling
back to the original evidence; current page fields do not rebase membership or
count evidence. Unsupported
filters/sorts or hosts retain the merged live server pages. Cached Mail keeps its
separate date-grouping policy.

Server membership evidence is captured separately from normalized field/link
updates, and local evaluation waits for network persistence. Filter/account/cache
generation changes discard old local evidence and continuation owners. Initial
network refreshes rebuild each loaded continuation chain from its new cursor,
retaining the previous owner until all previously loaded pages are ready (or the
server ends the chain). Failed replacements leave the old rows available and
report the paging error; explicit refresh waits for these replacements. A group
whose fresh initial page has no cursor drops obsolete continuations immediately.
The `graphql_cache.soup_grouped_refresh` span records the loaded page count and
replacement outcome. Group readers delegate paging
to this owner, so moving a continuation row cannot leave a second copy behind.
The initial cursor remains baseline metadata; paging follows the last loaded
server continuation, never a locally fabricated cursor.

The reconciliation core in `grouped/reconciliation.ts` deliberately ignores
candidates outside loaded pages: a bounded flat query cannot prove complete bin
coverage. Counts retain unseen server membership and apply proven deltas, not
loaded-row totals. Complete prior multi-value membership is necessary to prove
count increases: a row loaded in A can already belong to an unloaded part of B.
Restored cached pages cannot prove complete prior property membership: their
normalized values may be newer than their embedded bins. They use loaded
membership evidence only, without inferring count increases for existing bins.
Date rollover uses the original server bin as old membership. The
`graphql_cache.soup_grouped_local_evaluation` span records grouping field,
loaded baseline size and resulting bin count.

#### Mail window evaluation cost

Mail through-cursor reads start with the requested visible minimum plus one
lookahead row (bounded by the index page limit), then grow their scan size
geometrically only when the cursor is deeper. Previously each read started with
499 indexed rows and loaded their sort projections even for a 20-row window.
The shared `soup_filter_cache_adapter::mail` owner applies this policy to native
and browser engines. Cursor fingerprints are independent of page size; retained
server membership and the 5,000-row window ceiling keep their existing semantics.

Repeat the native benchmark with
`SOUP_BENCHMARK_FIXTURE=/tmp/mail-fixture.json cargo run --release -p soup-filter-cache-adapter --example mail_window_benchmark`.
It seeds 2,000 canonical threads in in-memory Turso and measures 20 warm through
reads at each window size. The optional fixture uses the Rust capsule encoder.
For worker/OPFS and JavaScript phase timings, serve
`src/lib/queries/soup/graphql/browser-test/vite.config.ts` from `apps/web`, then run
`bun scripts/benchmark-mail-evaluation.ts /tmp/mail-fixture.json /tmp/mail-timings.json`.
Set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` for a system browser. The runner throttles
the renderer 4x, isolates worker samples by operation/window, and separates
cache-read round trips from JavaScript projection. It does not measure network,
DOM rendering, or native IPC. Setup and warmup are excluded from reported runs.

On the measured 2,000-thread fixture, native median 20-row evaluation fell from
21.48 to 3.07 ms; browser filter round trip fell from 25.10 to 3.00 ms and total
cache-read/projection evaluation from 28.45 to 5.10 ms. A 499-row window was
approximately unchanged. The initial 20-row worker filter was 24.5 ms while
JavaScript projection was about 0.1 ms: the dominant cost was inside the worker,
not cross-worker transport or JavaScript materialization. These are fixture
measurements, not production p90s.

#### Cache notification coalescing

Native maintained views return a `registrationId` bound to the engine's retained
validated specification. The native host keeps at most 256 descriptors; subsequent
reads of the same descriptor send only its view id, registration token and
subscriber revision. Token lookup and the read share the engine lease. Replacement,
release, eviction or reset makes resume miss, so the host registers the complete
specification again. Older binaries without a token continue using full requests.
Revision/reset/delta semantics remain the same. Empty explicit-key selections
need only a fresh engine revision and send no unused selection document.

Soup's revision observer uses `subscribeToVisibleCacheChanges`: leading/trailing
250 ms coalescing while visible, one dirty refresh after visibility returns, and
serialized asynchronous reads. The maintained predicate reader
(`createPredicateQuery`) instead reads on each change through
`createHiddenDeferral`: at once while visible, once after visibility returns
while hidden, one read at a time. It keeps the highest revision it has been
notified of, because write and hydration notices arrive on separate paths and
can arrive out of order; a reply at or past that revision covers every change
seen during the read, and an older reply reads again, up to three times before
the reader shows an error and asks once more later. A read that fails after a
change asks again through the deferral. A generation reset clears the rows at
once and reads through the deferral too; initial and explicit reads run at once.
The
revision fence still observes every accepted notification before scheduling
work, so a late persistence acknowledgement cannot regain network authority.
Predicate snapshots publish revision progress independently of stable row/order
identities; the Soup adapter memoizes those inputs before materializing rows.

Hydration and foreground writes still emit notifications, but a shared
cache-core owner may attach `unchangedViews`: immutable observation tokens whose
displayed windows are proven unchanged through that notification's revision. A
write reply carries them only when its revision advanced and it was not a reset. Each accepted maintained-view
read or Mail page advertises its own token. Fragment reads bind recursive record
dependencies; the Mail compiler also binds the readable-account catalog's
`emailLinks` field, so unrelated fields on that parent do not wake Mail.

The owner uses the complete record/projection journal, validated predicate,
selected and baseline keys, and a proven full-window sort cutoff. A matching
entrant, selected dependency change, uncertain facts, optimistic composition,
journal barrier/gap, or evicted token prevents a proof. Observations are bounded
to 64 snapshots. Proof failure preserves the committed hydration or write and
broadcasts broadly. A foreground write records the proof's time and outcome. Native:
`graphql_cache.write.proof_ms`, `graphql_cache.write.unchanged_views` and
`graphql_cache.write.proof_failed` on `graphql_cache.native.write`, plus a
warning; native spans stay on the device. Browser: `cache.proof_ms` on a slow
write's `graphql_cache.slow_request`, and `cache.proof_failed` on one recorded
for any write whose proof failed, however fast. Older native engines omit tokens and continue conservative refreshes;
no new request arguments are sent across that deployed boundary.

Mail cutoffs additionally require a known matching lookahead row, tracked as a
record/projection dependency. Its continued membership proves the cursor still
exists. Exhausted windows omit that cutoff so older hydration can expose a new
continuation; deleting the last lookahead also invalidates the proof.

The subscriber skips only its exact accepted observation. Pagination clears its
proof until a through-read observes the combined window. Batched hydration
and write notifications intersect proofs across all writes. Calendar coverage commits
record their complete normalized deletion set in the same journal and carry the
same proof metadata, without changing calendar range invalidation. Quick Access search bucket
hints remain insufficient for Soup property/membership invalidation. Filtering,
sorting, proof decisions and maintained view deltas stay in the shared Rust
owners; screen components do not inspect changed entity kinds.

`soup.network`, `soup.cache`, and the initial `soup.local` pending phases join
existing route flows through paint. Incremental cache evaluations create no
standalone spans and do not compare no-op span identity. The shared Soup
telemetry owner aggregates predicate/local read counts, rows, changed-row
counts, retries, errors, discarded reads, durations, authority transitions and
stale-fallback durations into `graphql_cache.soup_updates.summary` logs at most
once per five active minutes per tab. It retains only fixed numeric categories,
uses no timers, and isolates exporter failures. Durations in that summary are
aggregate measurements, not duplicate duration attributes on operation spans.
`urql.reconcile` times the Solid bridge, and subscription cache application has
separate write/delete children and an effect count so transport waits are visible
per effect.

#### Grouped projection performance

Run `bun scripts/benchmark-grouped-soup.ts /tmp/grouped-soup.json` from
`apps/web` (set `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` for a system Chromium).
It bundles the production functions into an isolated Chromium page: 20 warmups
and 100 samples per case, with 100/1,000/5,000 unique loaded rows, property
(single and three-value), project and date groups. Projection reads real Solid
store proxies inside a tracked memo and indexes current page items for display
fallback; deterministic rows move groups or fail the
filter. Page merging uses ten-row continuations. Flat materialization is a
comparison, not equivalent grouped behavior.

The measurements isolate main-thread projection and page merging; they exclude
worker predicate execution, IPC, network, UI mapping and DOM rendering. A 4× CPU
throttle is a stress case, not a claim about any particular mobile device.

Measured on an Intel Xeon Platinum 8581C with Chromium 155.0.8059.79:

| Loaded rows, three-value properties | Group projection p95 | Flat materialization p95 | Page merge p95, before → after |
| --- | --- | --- | --- |
| 100 | 0.8 ms | 0.2 ms | 0.2 → 0.1 ms |
| 1,000 | 6.0 ms | 0.7 ms | 10.0 → 0.4 ms |
| 5,000 | 30.8 ms | 3.4 ms | 258.1 → 1.8 ms |
| 100, 4× throttle | 2.8 ms | 0.8 ms | 0.9 → 0.7 ms |
| 1,000, 4× throttle | 25.3 ms | 3.0 ms | 41.5 → 1.8 ms |
| 5,000, 4× throttle | 129.7 ms | 14.0 ms | 1,067.2 → 7.8 ms |

Page merging now accumulates each bin once instead of copying all earlier pages
for every continuation. The identity-read regression test guards linear work
without a machine-dependent timing assertion. Small loaded views have modest
projection cost; the 5,000-row reconciliation ceiling is not a frame-time budget.
Full property regrouping at that depth still exceeds a 16.7 ms frame, especially
under throttling, and needs incremental projection before claiming smooth bulk
updates at the ceiling.

Network responses must provide the schema's identity fields (usually `id`, and
`__typename` for abstract types) for normalization. They are not automatically
injected. Queries against other schemas, incremental `@defer`/`@stream` delivery
and arbitrary server-derived mutations are not promises of this API. A mutation
with no registered prediction still runs normally, and its normalized server
response updates subscribers. Existing websocket writers provide remote changes;
this work does not introduce a new server subscription engine.

Background hydration retains its existing opt-in notification contract. Soup's
local collection source opts in; ordinary foreground queries refresh on their
normal affected-operation notifications.

## CRM contact hydration

The auxiliary lane in `src/lib/queries/soup/backfill.ts` hydrates CRM contacts
alongside companies and foreign entities. Contacts require the explicit
`crmContactFilter: { literal: { include: true } }` opt-in; an omitted filter
returns no contacts. `SoupBackfill` already selects `GraphqlCrmContactFields`
under `items @cacheOnly`, so records are persisted without materializing their
payloads in the page. The backend scopes contacts to visible contacts in the
viewer's accessible CRM-enabled teams.

Checkpoint version 18 restarts scans saved before contacts were included. The
lane retains normal cursor pagination, retries, cancellation, storage-generation
checks, and `graphql_cache.backfill` telemetry. Subsequent passes refresh all
visible contacts because the contact filter has no updated-at watermark.

## Channel directory lane

The channel lane (`CHANNEL_SOUP_BACKFILL_LANE`, checkpoint `channel-directory-reconciled`)
caches every channel the viewer joined with the fields a channel list needs
(`ChannelDirectoryFields` in `channel-directory.graphql`): members, bots in
`botParticipants`, team, agent DM and latest messages. The channel filter has no
updated-at watermark, so every run is a full pass (`refreshAll`), 100 channels
a page with 250 ms between pages. Every page, the first and each continuation
(the cursor does not carry it), asks for `channelReads: PRIMARY`, so it reads
memberships as the REST channel list does: a replica that lags a join or a
leave would put a stale membership back. The server takes it only on a
channel directory page (`SoupRequest::is_channel_directory_page`), so a page naming no channel id with
an id filter is never sent. It pages by creation time (`CREATED_AT`),
which never changes: by updated or viewed time, activity or a view on another
device could move a channel the pass had not reached ahead of its cursor, and
the pass would never return it.

The lane's page fetcher (`queries/channel/directory-reconcile.ts`) also removes
what a pass proves stale. When a pass that started at its first page finishes,
each cached channel it did not return is read again by id, a hundred at a
time, on the primary, as the lane's pages are. A by-id page is evidence only
when it lists entity ids and either ends or returned every id it was asked for (a page
that reaches its limit carries a cursor). Its answer is as of the moment it
ran, and the viewer can be added back since, so each channel it no longer
returns is read once more on its own
(`ChannelDirectoryReconcileEntity`, the `user.soupEntity` read, four at a
time) before it is deleted, and one the primary shows is kept and written back
(`channel_directory.kept_by_primary`). At most 500 are confirmed on the
primary in a pass: the rest wait, and the pass fails (`deferred`) so the next
one goes on, rather than send the whole cache to single-channel reads when the
by-id read answers with nothing. Its reads are tried three times. A cached id the server
could not parse as a channel id is gone without a read: one such id would fail
the whole read. The deletes carry the cache session taken before the reads, so
the cache refuses them after a session transition, and a channel whose cached
record changed while it was read (the viewer was added back) is read again
instead of deleted, three rounds in all. The recheck and the delete are still
two cache calls, so a write landing between them is deleted too: every deleted
channel is read on the primary once more at the start of the next round (a
round of its own after the last), and one the viewer can read again is written
back by that read (`channel_directory.restored`). A failed read fails the
attempt. The page fetcher keeps the channels still to look at again, so the
next attempt, or the lane's retry of the last page, reads them first, and a
pass never completes with a deleted channel it has not looked at again.
A pass that cannot reconcile (it resumed from a cursor, a page lacked entity
ids, or the cache belongs to another viewer) deletes nothing; one whose cache
changed hands or generation, or whose reads or records kept failing or
changing, stops before its next round of deletes and keeps what earlier rounds
proved stale and deleted. Either fails its last page
(`ChannelDirectoryPassUnproven`), so its checkpoint is never marked complete;
the checkpoint id changed when this rule did, so a pass recorded complete
without reconciling is never read as one. The lane restarts every run at its
first page (`restartOnRun`); the previous pass's completion keeps the
directory complete meanwhile. A retry within a run goes on from the failed
page's cursor with the same page fetcher, which holds the evidence of the
pages before it (`resumesAfter`), unless the pass was unproven or storage
was replaced, which start the retry at the top. A page counts only once the
lane asks for the page after it: the lane saves a page's cursor after the
checks that follow its read, so a page whose checks failed is read again and
only that answer counts. A by-id read also returns
public and team channels the viewer opened without joining
(`isParticipant: false`), so the cache holds those too: a joined list filters
them out.

`queries/channel/directory.ts` is the app's only reader of the viewer's
channels: `ChannelDirectoryProvider` in `Root` supplies it, and
`core/context/channels.ts` reads it (`useChannelDirectory`, `useChannel`,
`useChannelLookup`, `useChannelName`). With the cache and its backfill on, it
reads the lane's records from the cache's channel search buckets, again on
visible cache changes and when the lane's checkpoint completes or fails, and
is `complete` once a pass of the lane finished in the cache's current storage
generation and the by-id read of every joined record that lacks a directory
field (another query cached it thinner) has returned it or found it absent;
another viewer's cache reads as empty. A read that failed keeps the directory
incomplete until a later read answers, so callers that decide from absence
never decide from it, and `readComplete()` reads the network. Only a scan
that read the checkpoint as complete before it started may make the directory
complete, and
a scan is dropped when the viewer or storage generation changed while it ran;
a storage reset (`onCacheGenerationChanged`) retires what it read at once.
Without the cache it pages the lane's own query (`ChannelDirectoryPage`) into
memory, never the REST channel list.

A cold cache takes about a minute to fill on a large account, so a lookup of
one channel answers `loaded`, `pending` or `missing`. An id no channel can
have (not a UUID, such as a mistyped link) is missing at once and never read,
since one would fail every id read with it. A channel a filling
directory lacks is pending, and the lookup reads it by id (batched, 100 ids
or 25 ms, two batches at a time), then rereads only the records that read
wrote; it is missing once that read returns nothing for it or the directory
completes without it. A returned id whose record cannot be read yet is read
again, and so is one a read without complete evidence did not return. A read
answers only for the record cached when it was sent, so a channel whose
record lost a field after a read returned it is read again, and so is one
whose record the cache wrote or changed after a read was sent that found it
absent (the viewer may have joined it since), whether that write lands
before the answer or after it. A read that wrote no record leaves the
directory as it was, and one whose records match what the directory held
publishes nothing. A batch still unanswered after 20 seconds has failed, so
one that never settles cannot hold a read slot. An id that failed twice stays
pending, and the failed ids are forgotten together at most every 30 seconds,
once the tab is visible: a lookup still asking for one, the queue of records
lacking a field, or the fallback's confirmations read it again, and an id
nobody asks for any more is not read. Readers that decide from absence
(section membership, scope checks) wait for `complete()`. Actions on a whole
built-in section (mute, snooze, mark read) call `readComplete(signal)`, which
always pages the network, as the REST list did for each action: a complete
directory can still miss a channel joined on another device since its last
pass. The pages read the primary page by page over seconds, so a change that
lands meanwhile can reach the cache and not the walk; the cached directory
settles each channel the walk and the cache disagree on
(joined in one and not the other) with a read from the primary
(`ChannelDirectoryEntity`, up to 200 of them, four at a time); a read that
fails keeps the walk's answer, and so does every disagreement past the 200th.
The walk is the action's own, not the directory's pages query, so the rail
aborts it, and the primary reads after it, when it unmounts. When the lane gives up in a generation, the backfill marks it
(`markSoupBackfillLaneFailed`, cleared by its next saved page, and kept in
memory for the tab when storage refuses the write) and the directory pages the
joined channels from the network instead. It does the same when the lane
stalls: the lane saves its checkpoint after every page in whichever tab runs
it, and 30 seconds with no save while the lane is unfinished (that tab closed
or froze, or a request hung) starts the walk too. Its membership is the
network's list, updated by each cached record that changed or was removed
after that read began; a cached record unchanged since is older than the
network's row, so a stale joined row the network left out stays out. A change
proves no membership by itself: a changed record the network did not list
shows only once a by-id read returns it, and a listed channel the cache never
held is dropped once a by-id read finds it absent. So does every record the
cache holds without every field: what the walk or the cache last showed of it
no longer holds. A channel joined after the walk read its page, or rejoined
after the viewer lost it (its record removed, or kept as a nonmember's),
cached first by a query without the directory's fields, is listed only once a
by-id read lands it with them, and a lookup of it waits for that read; a
listed one the read finds absent is dropped. A read that returned a channel is
forgotten once the cache removes that channel's record or holds it without a
field, so a rejoin is read again.
Those reads decide only with complete evidence (a cached record cannot vouch for a channel the viewer
may have lost), and the directory is complete only once each has returned
its channel or found it absent; until then a lookup of an unlisted channel
one of them decides is pending, and a listed one answers with the network's
row, as `channels()` shows it. A channel such a read found absent whose
record the cache changes after that read was sent (the viewer may have
rejoined it) is read again. A record that loses a field keeps what the walk
last saw of it, so its later removal still drops the row. The rows, the walk's
status and the reads still open are published as one value, so `complete()`
never pairs one with another's older state, and a read that settles without
adding or removing a row (it failed, or returned a listed channel) changes
only which reads are open. The cache writes the walk's pages after answering
them, so the directory waits for those writes (at most 10 seconds; the
`channel_directory.fallback_pages_written` span attribute counts the pages
the cache wrote, -1 when they did not settle in time) and then reads the
cache again before showing them: what the walk wrote counts as
held, and only the rest wait for a by-id read. A storage reset or a
change of viewer under the walk starts it again, since what it saw went with
the old cache. A lane pass that finishes later stops the walk and makes the
cache answer alone again. `failed()` says
the directory is not complete and that read failed; `retry()` reads again.
Channel writes outside the cache's soup updates (join links, renames, new
DMs, people added or removed) call `refreshChannelDirectory`, which rereads the in-memory directory,
reading again after a first read that was already in flight; a full read
(`readComplete()`) walks the pages itself (`walkCurrentJoinedChannels`) and
walks again until no write of that QueryClient landed during its walk. Those pages, and the cache's soup update, trail the write: the
pages take seconds to read again, and the update arrives a second or more later. So a
caller that names the channels it wrote (`refreshChannelDirectory([id])`;
message sends name none) also reads each one from the primary
(`ChannelDirectoryEntity`, network only), and both directories of that
QueryClient show the result (`own-writes.ts`) over whatever their source
still holds, for at most a minute, until the source shows it or a later
update. A channel the viewer can no longer read leaves the list the same
way, and channels the write deleted (`removed`) leave it without a read. A
read's writes share one hold, and those its source caught up with go in one
change, so a bulk deletion of thousands of channels publishes the directory
once as it lands and once as it goes. Once
the source shows a write, it is let go for every directory, so a later
removal or update is the source's to show. Each directory watches a channel
from the moment its read is sent (`send`, then `settle` with what it found),
so a channel its source lost while the read was in flight counts as removed
after the write. Whether the viewer is in a channel is judged by their join
time, since removing someone leaves the update time as it was: a write that
has them in lets go once the source showed them in since that join and then
out, and one that has them out (a leave, or a channel they can no longer
read) holds only while the source lists them in it as it first did. Writes
carry the account, the sign-in session and the order their reads were sent
in, so an earlier read never replaces a later one; a storage reset or a new
sign-in lets them all go, with the reads still in flight. A write of many channels reads at most twenty, four at a
time; a link join, whose response names no channel, reads none. A read that fails, or that lands after the account
changed, holds nothing (`channel_directory.own_writes` span).

A read sent before the viewer left a channel (an event's refetch, a by-id
read, another list's page), or a replica read sent just after, can land the
channel back in the cache as joined. The cached directory remembers each
joined channel it saw leave its complete list (removed, or kept as a
nonmember's) and, 10 and 60 seconds after the leave, reads any that came back
joined from the primary (`queries/channel/directory-departures.ts`, at most
200 followed at once, four reads at a time): a channel the viewer is in again
is forgotten, one they are out of is written back by that read, and one they
can no longer read is deleted the way the lane deletes
(`removeChannelsGoneOnPrimary`: only the record the read decided on, read on
the primary once more after the delete). Nothing is hidden meanwhile: the
channel shows as the cache has it until a check decides. A failed read waits
for the next check. Departures live only in the page: a reload or a new
storage generation forgets them, and so does a leave no open page saw; the
lane's next pass reconciles those (`channel_directory.departure_recheck`
span). The viewer's
own views reach no soup update, so the channel view
hands each recorded view to its tab's directory (`recordView`). That
directory lays it over every record it reads for the rest of its life, so in
that tab a page, a by-id read or a refetch read before the view never shows an
older one. The cached directory also writes it onto the channel's cached record
(`queries/channel/viewed-at.ts`, one stamp of a channel at a time, never
moving back the view it read; two tabs stamping one channel at once can leave
the older view), once the record exists, and again over a later record that
holds an older view; other tabs see it when they read that record. Without
the cache another tab shows it once its own pages are read again. Views made
on another device reach no soup update either, so a cached record keeps the
view it was read with until a pass of the lane rereads it: the cached
directory's `viewsCurrent()` turns true only once a pass that started after
the page loaded (`performance.timeOrigin`) has finished in the current storage
generation, judged by the checkpoint's watermark, which is that pass's start.
The in-memory directory is current once its pages were read in this page:
pages restored from the device (kept for a week) are read again on mount and
count only once that read lands. Until
then `useChannelLastViewed` also asks `user.channelViewedAt` when a joined
channel opens and shows the later of the record's view and the answer (the
record's on no answer within five seconds); a tab that does not run the
backfill stays not current until a pass starts after it loaded. A channel
mention in rendered Markdown waits up to five seconds for a pending lookup.

Opening a person's DM answers from the directory only while it is
`removalsCurrent()`: no channel removed since the page loaded can still be
listed. A removal published while no soup update reached the cache (the socket
not yet connected or closed, the server not yet listening in the first seconds
after it acknowledged the socket, a subscription that ended or failed, an update
the cache failed to take, the cache unavailable) never reaches it, so the cached directory is removal-current once a pass has finished
that started after the page loaded and after updates last began reaching the
cache without a break (`graphqlSoupCacheUpdatesLiveSince`, kept by the
subscription lifecycle). The in-memory directory hears of no removal after its
pages were read and never is. Otherwise the DM lookup asks the server; nothing
starts a pass when updates resume, so it does until the next pass finishes.

A by-id batch is a `channel_directory.by_id` span in the trace of the view
whose lookup asked for its first id (`useChannelLookup` passes
`useFlowTrace()`), so a channel opened on a cold cache shows its read under
`view.*`. It records `requested`, `returned`, `unreadable`, `timed_out`,
`retried` (ids read before) and `queued_ms`: from the oldest id's request or
retry to the read, the batching wait plus the wait for a free read slot. A
retry is read in that view's trace too, until the id settles.
`channel_directory.read_keys` records `keys_outcome` (`read`, `unchanged`,
`stale`, `scope_changed`) and
`channel_directory.fallback` its `fallback_outcome` (`loaded`, `failed`). The
reads under these spans, under `channel_directory.reconcile` (each by-id batch
of a pass) and under `channel_directory.own_writes`, are sent inside the span,
including those that start after an await. `useChannelLastViewed`'s ask is a
`channel.last_view` span in the opening view's trace, whose
`channel.last_view.outcome` says whether the open used the answer (`used`) or
why it stopped waiting: five seconds passed (`timed_out`), the directory's
record settled the open first (`superseded`), or the open closed (`closed`).
Each stop aborts the request, so the span ends as the open stops waiting.

## Authoritative Mail membership repair

The shared Soup adapter reconciles supported `UPDATED_AT` Mail first pages
inside `properties::augment_authoritative`, under the same engine lock and
transaction as their normalized write. It compares up to 500 local matches
against returned IDs, bounded by the last canonical view timestamp and ID when
`nextCursor` exists. Exhausted/empty first pages cover the whole matching slice.
Missing matches become durable incomplete projections, not deleted records or
invented archive/signal facts. Mail retention excludes explicitly invalidated
(`Dirty`) baseline rows in the same projection scope unless an optimistic shadow
takes precedence; an older open view cannot restore the revoked evidence.
While a write to the row is queued, an older view's baseline can still list it,
until the write settles.
This differs from missing metadata, which still retains same-query membership.
Full canonical snapshots restore their proof;
partial patches cannot. Backfills, cursor pages, incomplete responses,
unsupported predicates, and identity switches do not supply this negative
evidence. A row with queued writes is invalidated only when its authoritative
facts, and those facts after each prefix of the queue, all still match the page:
then no queued write explains the omission. A queued mark read cannot keep a
thread trashed through REST listed, while an archive whose Undo is still queued
keeps the restored row. The existing authoritative-write telemetry covers
this preparation/write path; no new worker command or database migration is needed.
See [cached Mail verification](../../../docs/agent-guide/email.md#cached-mail-filtering).

## Bounded Quick Access search

Typed cache search binds normalized subsequence patterns into Turso and streams
matching compact projections into a Rust heap of at most `limit + 1` documents.
It no longer retains per-bucket text catalogs. Matching and ranking semantics,
optimistic overlays, and indexed empty-query browsing are preserved; leading
wildcards still scan selected buckets. Storage schema 12 makes the browse index
covering by appending search text and source hashes. Native caches upgrade in
place through the registered 11 to 12 storage step, keeping queued mutations;
browsers open a fresh `s4.v4.t12` file and do not replay older files' queues.
Existing cleanup safeguards for those older files remain. That streaming-search
cutover did not change the record format or schema epoch. See
[streaming text search](../../../docs/architecture/graphql-cache.md#streaming-text-search)
for the memory boundary and native/OPFS verification.

## Contact cache foundation

Projection 5 indexes only viewer-scoped `GraphqlContact` records into `person`;
public profiles and the authenticated viewer record do not establish directory
membership. Names and emails share the existing streamed matcher. Search replies
advertise `projectionVersion`, absent on older native engines, so future callers
can gate contact search rather than interpreting unsupported projection as empty.

`ContactDirectoryBackfill` persists nodes through hydration and returns the
generated cursor-only projection. Hydration omits viewer contact-page and exact
lookup wrappers. Foreground contact query variants share Soup/database views' 64-page / 2 MiB
budget; retention version 2 compacts older viewers without clearing entities,
queue state, or storage generation.

Contact synchronization shares Soup's authenticated leader and rollout gate.
Fetch-only transport returns one 500-row page for explicit scoped admission:
the core checks the captured generation and expected/response identities under
the same engine lock as the write, without switching accounts. Coordinator
protocol 17 forwards that scope and contact admission fence; native hosts refuse
guarded writes on older engines. Capture admission before fetching. Checkpoints
advance only after persistence and a generation recheck.
Invalidations coalesce on a 15-minute cadence without interrupting active scans;
hourly passes refresh names. Scan omissions never delete records. The same lane
then scans at most 500 raw cached contact records per keyset window and verifies
scoped IDs through the existing exact lookup. Only validated requested-ID omissions
permit removal. Checkpoint v2 (v3 while `enable-contact-lists` selects contact lists) tracks hydration/verification and completes only
after the verification pass; failures/interruption resume at the last committed
cursor. No directory-sized seen set or extra synchronization endpoint is used.

Contact admission is fenced by the existing single-owner engine, including
identical positive responses and no-removal verification. This prevents late
hydration resurrecting removals and late absence deleting newer observations.
Unfenced network/optimistic contact writes reject; context-only stubs remain
non-membership. Deletions publish committed dependency/person invalidations,
not hydration-only hints. Deploy the canonical-ID lookup fix before client
removal checks; older lookup omissions cannot safely prove absence.

The first UI consumer is `/app/debug/data`: its contact card uses one replaceable
50-row window, with immediately collected query history. The reader validates
viewer identity and storage generation around cache reads, preserves target user
IDs, and uses bounded server pages for cold/unsupported caches. Offline windows
remain explicitly incomplete; authorization failures never become cached successes.
Server continuations stay server-side even if hydration finishes between pages.
Exact ID/email resolution derives only requested viewer-scoped UUIDv5 keys
(verified against shared backend fixtures) and projects bounded records offline.
Online batches check current membership; omissions never resurrect cached rows.
Guarded foreground hydration warms returned contacts on supported engines.
Calendar search organizer/attendee filters now combine bounded suggestions with
independent selected-email labels and do not use the global full-list hook.
Their avatars consume resolved names rather than adding name-store history.
Drive creators and CRM Notes creators now use the same reads via lazy option
sources in the shared list filter menu and mobile drawer. Selected IDs and Me
remain separate from the bounded visible page; selection changes do not shuffle
clicked rows or accumulate prior pages. Only replaces the whole current group,
including selected IDs outside the page. Tasks' AI-filter catalog and CRM company
owner/team semantics have not been changed.
Remaining ranking end-to-end validation and whole-app acceptance are tracked in
[the contacts checklist](../../../docs/design/disk-backed-contacts.md).

### Deterministic person-policy foundation

Ordinary entity/name scoring remains corpus-independent. Personal suggestions use
policy 5: exact names, all-word prefixes, then literal contains, then address
terms, recent-first with
identity ties. Complete addresses and Macro IDs cannot match display-name aliases.
Command keywords keep their separate matcher; reference evidence stays policy 4.

The core's new person-policy API stores local DM recency/command-target and
secondary-inbox facts as private fields on existing normalized record keys. Only
server-supplied complete contact records can rank. Context snapshots use scoped,
compare-and-set begin/patch/commit epochs; patches cap at 500 and incomplete
snapshots report pending, not an empty directory. The indexed reader probes bounded
posting/rank windows in the existing predicate index and retains at most `limit + 1`
winners, applying exclusions and DM deduplication before stopping. Complete matching
streams handle insufficient rank probes; arbitrary candidate truncation is not valid.
Point reads use the covering contact-payload index in unpublished schema 12. There
is no new database/table, schema cutover or remote search fallback.
The core hoists viewer namespace hashing and keeps exact key validation with a
stack buffer. Shared automated-mailbox eligibility retains all existing semantics
while fast-rejecting nonmatching local parts. `CacheHost.people` now exposes state,
update, search, bounded reference resolution and local SQL through coordinator
protocol 17 and dedicated native commands. Local SQL uses the existing predicate
index, not another database or a directory-sized Rust/JS relation; its adapter
returns only bounded final results. Browser SQL now consumes this capability,
including offline; it never sends statements to a new server read endpoint.
Reference results retain at most two witnesses per
requested label, not a directory catalog. The reference read requires a bound viewer
without binding one itself, and publication is required only for inbox exclusions.
Missing reference support is independently unsupported on older hosts; scope/storage
failures remain fatal. The app-wrapper/worker/OPFS fixture exercises this complete
boundary, including retirement and stale/foreign scope rejection.
The frontend reference query owns one current label set and a serialized reader
(one active physical scan, one replaceable pending input). It captures backfill
completeness before the scan, keeps incomplete evidence unknown, and uses fetch-only
exact server stages when necessary; literal identities have separate point lookup.
Cache hints wake readiness transitions, not an HTTP rescan on every hydrated page.
The app's retiring-host wrapper forwards this capability through the current host,
including methods captured before disposal. Retired reads report unsupported;
retired context writes reject instead of acknowledging a discarded publication.
Ranked continuations bind scope, policy/layout, publication epoch and live contact/
context tokens. Same-epoch patches invalidate pages without staling them on unrelated
cache writes. Bounded target lookups suppress prior DM aliases; short/empty pages
still continue. Frontend person invalidations fence pending replies and restart paging.
Rust-derived Zod contracts validate ingress and bounded replies; missing native
commands/older WASM report unsupported reads and reject writes. Scope and storage
errors are never swallowed. Context updates publish person hydration hints only.
Host/worker/native spans record operation, counts and opaque correlation metadata,
never names, addresses or search text; live trace connectivity remains unverified.
The channel/inbox context publisher now runs under Soup's existing leader and
rollout/generation gate. Ownership-tagged selectors reuse scoped query data without
contact-directory reads or app suspension. A committed snapshot is followed by
changed/removed-peer patches, at most 500 rows per write and 500 pending IDs. Changes
to an in-flight ID survive its earlier ack; overflow and uncertain writes start a
new epoch. Missing inputs pause rather than publish emptiness. Source changes
coalesce for 250 ms, with three exponential retries and reconnect wakeup; lost
scope or unsupported hosts stop until the lifecycle changes. Context maps scale
with existing DM peers/inboxes; full channel sources are still in memory.
The web full-list query/hooks, shared recipient pool and manual contacts GET
wrapper are removed. Message/native-share/websocket invalidations now issue only
coalesced `requestContactRefresh()` hints; deployed backend and SDK APIs remain
compatible. Quick Access reads a bounded, growing person list rather than a global
contact item index. Commands/mentions forward typed queries; CRM alias matching
uses exact lookup for only the current 50-row CRM window. Soup facets and property
pickers preserve selections separately. General Soup creator menus and chips use
lazy contact windows; assignees stay team/agent-scoped. Closed-chip labels resolve explicit IDs independently,
without directory-sized maps. Unassigned is a local value, not membership.
Query-driven comboboxes retain typed input across page/metadata replacement.
CRM Owner chips use the same lazy source/selected-label separation, while header
options stay team-scoped. Local empty values never enter membership lookup.
Native policy 5 order survives command/DM merging, mention ranking, recipient
composition and property selection. Empty property browsing alone pins self. Document/project/call discussion mentions
also delegate to that window; channel/CRM/explicit rosters stay scoped even while
empty. Agent transforms decorate only current rows, keeping original native
metadata for unchanged people. Recipient policy excludes automated mailboxes
before the result limit unless a full address was typed. The policy floor is generated
from Rust alongside the transport schemas; older replies remain unavailable. Partial
sync returns local partial windows, and explicit refresh schedules background sync.
Creation/sharing and main email recipient controls now own paged sources; email
threads retain scoped addresses, not an address book. Channel invitations and
participant pickers also use those sources, with existing roster IDs excluded and
empty continuations retained when a roster exceeds the native exclusion budget.
Universal Input recipient/search/guest references now use complete per-label evidence
and independent picker/mention windows. Tasks filters use lazy windows too; their
planner extracts references without a personal catalog and resolves complete evidence
before applying any constraints. Inline checklist labels resolve only task-referenced
IDs in bounded batches, not a directory map. Onboarding filters bounded local browse
windows to its approved domain and retains at most six non-self emails, with zero-history scoped queries.
Linear import resolves only uploaded assignee labels in serial bounded exact batches;
manual mapping uses personal property windows and keeps explicit choices separate.
Its retained names scale with the uploaded file, not the personal directory.
Browser SQL compiles dependency metadata and executes direct people reads through
`CacheHost.people.readSql` in existing local Turso. The ordinary row source accepts
only bounded explicit people keys for joins, never a directory array. A complete
same-generation backfill checkpoint is required before and after a read; its final
commit notification wakes pending queries after the page acknowledgement. Scope,
compiler metadata and input ownership fence answers, and each observer retains one
physical operation plus one replaceable input. The unnecessary `/databases/read`
endpoint/client is removed. Fresh queries work offline once synchronization is
complete; unsupported/incomplete reads stay explicit. The frontend correctness
pass covers real compiler/controller/local-cache composition, including explicit
refusal of non-ID join hints rather than misleading empty results. Current whole-app
memory/latency and physical-device acceptance remain open. PostgreSQL SQL feature
parity and arbitrary join expansion are not requirements of the contacts-memory plan.
Calendar create/edit, event-detail guest actions and AI-draft
composers now use bounded property windows with event-owned guest extras. Chosen
names stay in selection metadata rather than a directory map, and person pages
are not truncated again by the property UI. Shared scoped exclusions bind the
full roster while capping native IPC; continuations retain oversized-roster gaps.
Universal task-property inference now uses complete
per-label reference evidence instead of the shared pool, with ambiguous/incomplete
names unresolved and manual properties taking precedence. Other Universal Input
modes prefer a unique full name before first-name matching; explicit addresses
never match another person's display-name alias. Chosen display metadata stays
separate from automatic name evidence.
Shared display-name getters and participant labels now share the existing QueryClient:
active readers pin their names, while idle entries cap at 512/512 KiB and expire after
ten minutes. Requests are serialized in at most 500-ID batches with 500 queued IDs;
no separate promise backlog or directory map is retained. Scope changes/disposal
cancel transport and a 30-second abort deadline bounds requests. Name TTL is ten minutes,
with stale labels retained during refresh and a 30-second later-access failure retry;
reconnection wakes active failures without refetching idle history.
Private labels and bearer-token reuse are fenced by account/session transitions;
manual overrides and released/replaced entries reject old responses. Debug seeds
are session-owned. This cache does not establish personal-contact membership.
Whole-app memory/latency acceptance remains pending.

## Cached email Quick Access

The disposable Quick Access projection is version 6; version 6 includes the local-part contact label fallback in matching. Version 4 added task
projects (`GraphqlSoupInitiative`, bucket `initiative`), searched on their display
name with viewed-first recency read from their embedded `metadata`. Email rows index the thread
subject, latest sender name/address, and embedded `senders` names/addresses, so an
earlier sender remains searchable after another participant replies. Snippets and
message bodies are excluded. The frontend materializes only matched thread keys
with `EmailQuickAccessFields` and uses the projection text for ranking and pending
query filtering; cache hydration, visibility, and deletion changes refresh rows.
The device cache can hold threads from other members' inboxes (the Shared
backfill caches threads shared with the viewer; the thread view caches a
teammate's thread opened from a CRM record), and the projection is
viewer-independent, so the materializer lists a
thread when its `linkId` is one of the viewer's email links
(`useEmailLinksContext`, the scope Mail's `owned_scope` reads) or when Mail's
Shared view admits it. A typed query takes the search's 500 best hits across every
kind before this filter runs, so a broad query can list fewer than 500 rows
while more of the viewer's threads match (a typed search has no continuation
cursor; a ranked cursor in the engine would let it page). The hits outside the viewer's links are checked in one
`entityFilter` Mail page per search page, view `ALL`, `shared: ONLY` AND an `or`
of their thread ids (`sharedThreadsFilters`), so it costs one cache read when
some hit is outside the links and none when every hit is the viewer's own. A
page answers at most 499 rows, so the outside hits are checked in engine search
order, the order the cache search returned them in before Quick Access merges
buckets and ranks names, and those past the first 499 stay out (a shared thread
high in the final rank but past 499 in that order stays out too, which fails
closed); a single id is
paired with the nil id, because the cache looks a set of ids up by index but
scans Mail in sort order for one. A missing or revoked share, an invalidated
row, an `incomplete` or `unsupported` answer and a failed read all keep the
thread out (`quick_access.shared_mail` span). A revoked share is known only
once the thread's record is rewritten without it or the Shared backfill's full
scan invalidates it, which `shared_threads` in
`crates/local_cache/soup_filter_cache_adapter/src/mail/test/` covers; the web tests only
check that each evaluation asks again. That test and the web builder's read one
fixture of the filters the web sends
(`crates/local_cache/soup_filter_cache_adapter/fixtures/web-shared-threads-email-filter.json`),
so either side changing alone fails a test. Until the links read answers (a cold
start, or offline), the viewer's links are the ones the cache holds for the
signed-in account: the `GraphqlUser:<id>` record's `emailLinks`, which the
`MailAccounts` read writes and Mail's `owned_scope` reads too, read by key
(`QuickAccessViewerInboxesFields`), at `typed-search` rank for a typed query and
the default rank for a browse with none, and used only when its `id` is the
signed-in user (`quick_access.viewer_inboxes` span, `search.viewer_inboxes.typed`).
One read that finds inboxes serves a list's queries for one user, cache revision
and rank (`createViewerInboxes`), so a typed query never waits on a browse's
read; one that fails or finds none is made again by the next query, because
`MailAccounts` may write the record within the revision. The
other buckets never wait on it: the email rows join as a late completion when
it answers. `viewer_inboxes` in the crate's Mail tests checks that what
`MailAccounts` writes answers this read, against the fixture
`crates/local_cache/soup_filter_cache_adapter/fixtures/web-viewer-inboxes.json`, which a
web test keeps equal to the generated documents. With neither it lists no
cached thread, and a change of links replays the search.
This needs no new persistence: the record lives and retires with the cache. The share read never
holds the rest of the page back: the materializer returns the viewer's own
threads at once with a promise of the shared ones (`withShared`), and
`createProjectedList` lists the page's other buckets and those threads, marks
the query answered, then lists the full page in rank order when the read
answers (`quick_access.complete_rows`, with `search.completion_count` and
`search.pending_count`). The materializer names the threads that read decides
(`pendingIds`): a replay or a narrower query that publishes before its own read
answers keeps those already on screen in place, so a shared thread does not
drop and come back on every cache change. For a typed query the read ranks
`typed-search` with the search's rows; it carries the list's supersede signal,
so a superseded query sends no share read, and an answer that arrives after it
lists nothing. Both checks stay in the materializer, which every Quick Access
list goes through, and use only the existing `entityFilter`, whose desktop
command never receives the rank, so native binaries already released get them
with the web bundle.
Desktop Command K explicitly excludes the email bucket; mobile Search includes it.
Unsynced email working copies merge into that bucket before any normalized
thread exists, using the same account-scoped recovery source as Drafts. Local
subjects take precedence over stale cached copies; sync retires the recovery row.
The backfill leader also warms `MailAccounts` concurrently with paged hydration
so first-use offline composition can resolve sender ownership and aliases.

Normalized email Quick Access results require a healthy normalized cache; local
recovery rows remain available even if the cache host is unavailable. The legacy
REST sources do not supply email Quick Access rows. Do not change the backfill
to make a test pass.

Opening an older cache rebuilds search documents through the existing projection
version mechanism, preserving normalized records, pending mutations, and storage
generation. This does not expand hydration: automatic backfill remains 90 days of
signal email and 30 days of noise email, plus any other cached threads. Explicit
full-text search reaches older uncached mail.


### Foreground writes and background hydration

Native `EngineAccess` reserves FIFO mutex turns for foreground commands.
Background hydration waits on release notifications without reserving a turn;
a foreground authoritative write advances the admission epoch. A waiting page
whose epoch is superseded returns an error before touching storage. The worker
owner applies the same rule by rejecting earlier queued hydration within the
current lifecycle segment. Foreground write order is preserved. An already
running storage transaction finishes atomically. The browser worker runs a
hydrate or a network query write in steps (`prepareHydrate` or
`prepareWrite`, one `stepWrite` per projection pass, `stageWrite`, then
`commitHydrate` or `commitWrite`) and answers the read-only requests that
arrived between them, the ones its queue would rank ahead of the write were
it still queued first. Nothing that writes runs between them, and neither
does a read of an operation the write is about, which lends the write its
priority, nor a read the queue ranks behind a request that writes (a local
change queued meanwhile still shows in every read after it). A teardown
can't run then either, and what waits for it lends only to the write. The reads between two steps run for at most 50 ms, and none runs once
the WAL owes its 2 s flush, so a stream of reads can't hold the commit or
the flush back. The passes and the stage compute the write while they only
read, so a read waits for one step and the commit that blocks reads is
short. The response itself is written only by the commit; the one write
before it is the first pass finishing a pending Mail attachment backfill
for a first page filtered by attachments, which the worker would otherwise
write as idle work and which holds on its own. A crash, a close or a latched
reset between steps leaves the cache without the response, and the commit
writes whole when anything changed since the stage. A write that resets the
cache for another account forgets the previous account's salvaged queue at
its commit, not before.

The worker queue ranks, from first to last: local changes (enqueue, claim,
commit, rollback, `invalidate`, `delete-records`), typed searches and their
row reads, user-visible reads, other reads, network writes (`write`,
`calendar-commit`), then background hydration and sync. Authoritative writes
(network writes, hydrates, sync pages, commits, deletions) keep arrival order
with each other: one queued behind the first lends it its priority, so a
local commit behind a network answer pulls that answer ahead of reads. An
operation's reads never pass a network write about it (`operation-order.ts`):
a read of X queued after the write waits for it and lends it its priority,
and a read of X already queued when the write arrives moves behind it. Other
reads may run before a network answer that arrived earlier; they see the
cache as it was, and the write's change refreshes them.

Soup backfill treats this supersession as flow control: it refetches the same
cursor after a short interruptible delay, preserving its checkpoint. Ordinary
network/storage failures retain the lane's existing bounded retry policy.
Calendar range and delta callers await their persisted occurrence fetches
before sending coverage/replacement commits; those commits may supersede
unrelated queued hydration just like other authoritative writes.

`graphql.subscription.cache_queue` times preceding effects from the same
subscription operation. `graphql.subscription.cache_apply` starts afterward
and includes host readiness, IPC, engine admission and persistence. Native
writes and deletes have no IPC deadline (see Native IPC transport), so a long
apply is a slow engine queue, not a timeout. Apply/write/delete spans carry
`cache.failure` from the bounded cache error classifier; use it with
`cache.effects_applied` to separate engine failures from slow applies. Native
engine admission has a `graphql_cache.native.lock` phase, emitted once by `EngineAccess`
for each foreground or hydrate acquisition. Its `graphql_cache.lock.wait_ms`
includes waiting until admission or supersession, not time holding the lock. Native scheduling changes require a
rebuilt native binary; older installed binaries retain their scheduling.

### Native IPC transport

The Tauri host coalesces identical concurrent `readQuery` calls, including their
operation registration identity. It never retains a completed result. Commands
and native change notifications invalidate pending-read reuse, so writes and
resets cannot cause a later caller to share an older read. Conservative operation
invalidations coalesce until the next task. Before delivering field patches,
cache changes (including resets), hydration or mutation settlements, the host
flushes earlier invalidations so other observers cannot overtake them. Disposal
drops pending callbacks.

Tauri cannot cancel a command, and the engine runs commands one at a time, so a
caller that stops waiting loses only the outcome of work that still happens,
with one exception. Timed commands other than init carry a `requestId`, and on
timeout the host sends it to `graphql_cache_abandon`. A read on the engine's
read path (`read`, `watch`, explicit keys, search, people context and search,
entity filter and resume, calendar range, query inspection, current authority)
that has not yet started reading keeps its place in the queue, and when its
turn comes it finishes any interrupted retirement, as every read does, and
gives the engine back without reading, so reads nobody waits for
do not hold the engine ahead of live ones after a stall. An abandoned read of
an operation registers that operation against every change and drops its
retained watch view instead of reading: the next write reports it, and its
next watch reads it whole. A read marked after it started reading finishes.
Native ignores the id on a live-view release, so a disposed view still frees
its slot, and on the other timed commands.
As in worker-host, only reads and initialization have the ten-second deadline:
a read falls back to the network, and every request waits behind init. Writes,
hydration, queue claims and settlements, deletes, invalidations, teardown and
clear wait for the engine's answer. A timeout would report a failure for a
commit that still lands, and callers act on it: the mutation queue runner holds
later edits for its five-minute lease after an unconfirmed commit, and a failed
logout clear rotates the cache scope, which the running native engine refuses
with `graphql cache scope mismatch`.

The deadline counts only time the page runs on time. When the page itself
stalls (an occluded or napping macOS window, a long task), the overdue timer
would otherwise run before an answer the engine already sent and fail every
request in flight at once, so a timer that fires more than a second late starts
a new window.

Native live views advertise a specification-bound registration token. The host
retains at most 256 descriptors and resumes an unchanged specification from its
id, token and revision; a missing registration triggers a full request. Changed
specifications, release, reset and disposal invalidate retention. Older
installed binaries omit the token and keep receiving full requests. Empty record
selections fetch only the current revision, with no unused fragment.

A live view can name a row shape (`row: 'channel-list'`): the engine then
retains, diffs and sends that row instead of the selected record, so a patch
names a row field. The page keeps every live view's rows as immutable values:
an update replaces the rows it changes and keeps every other row's object.
The page asks for a row only while the host says it shapes rows
(`liveQueryRows`), and the host marks each reply to such a request (`row`),
which is what the reader trusts. Native hosts send these requests through
`graphql_cache_entity_filter_rows`; on a binary without that command the host
reads selected records through `graphql_cache_entity_filter` for the rest of
the session and the page shapes them with the TypeScript port, which a shared
corpus pins to the engine's rows.

Server rows reach Soup the same way. `LiveQuery` publishes, beside its store, a
snapshot of each result that shares every unchanged subtree with the one before
(`shareQueryValue`: keyed list items match by entity key, so an insert, a
removal, a reorder or a refetch keeps every other row's object), and Soup reads
server rows from it (`querySnapshot`). A Soup mapper therefore walks a plain
record and runs again only when that record's object or an option it reads
changes; there is no per-row version signal.

`graphql_cache.ipc.request` is a `perf`-class span (`sampling: 'perf'`) that
records command and outcome, plus `graphql_cache.ipc.page_stall_ms` when a page
stall extended its deadline. The webview does not re-encode read
arguments to count bytes or create spans for notification callbacks.
`graphql_cache.ipc.notification` in the native emitter measures serialization and
emission, recording the single serialized payload's byte count. Native read, watch,
write, and hydration spans include the shared owner’s lock-wait child phase,
with `graphql_cache.lock.kind` set to `foreground` or `hydrate`. Native receive spans
carry the originating webview trace id, since the native logger does not adopt
the browser OpenTelemetry context. No payload content is
recorded. Broadcast operation notifications carry operation ids and optional field
patches, without a redundant entity-key list. The native emitter serializes once
and uses `emit_str`; consumers still receive ordinary JSON events.
