# Teammate provisioning as one reconciler

Status: proposal. No code changes yet.

## Why

An agent teammate is a set of resources owned by other systems:

- an account and a team seat;
- a workspace repo;
- a computer;
- the keys and repo token issued when the computer enrolls;
- a mailbox;
- connections;
- vault grants;
- clone tokens.

Today `crates/team_agents` wires each one by hand, in two request paths:

- **Invite:** `service.rs` `invite`, with an `Undo` that lives in memory.
- **Remove:** `service/removal.rs` `remove`, `finish` and `undo_invite`, one fixed sequence each.

Each step can be repeated safely. But neither an invite nor a removal is recorded anywhere durable, so a half-finished one only finishes if someone runs it again. These are the half-states seen or possible today:

| # | How it happens | What is left |
| --- | --- | --- |
| 1 | The invite's process dies mid-way. The in-memory `Undo` is lost. | Account, seat and seeded repo with no computer. The roster shows "Failed" after 10 minutes. A retry with the same purchase key answers `InviteInProgress` forever. |
| 2 | The invite's undo fails a step. Every step logs and continues. | Whatever that step owned: the account, the seat, or the `team_user` row. |
| 3 | The invite's undo never revokes connections. | Connections that outlive a failed invite. |
| 4 | The removal request is cancelled mid-flight (the Pickle 1916 case). | Computer released; keys, connections, repo, membership and seat still there. Nothing on the server finishes it. |
| 5 | The mailbox release fails during removal. That step is best effort. | Provider inbox and `agent_mailboxes` row orphaned. Nothing ever retries. |
| 6 | Removal is asked for while the computer's purchase is still confirming. | It is refused, and the admin must try again later. |
| 7 | The computer's failed-first-start undo (`UndoAgentInvite`) needs `COMPUTERS_AGENT_EFFECTS`. | Without it, the agent of a released computer stays seated. After 10 attempts it logs and gives up. |
| 8 | The teammate's status is derived from the computer alone. | A missing mailbox, repo or keys never shows anywhere. |

Two fixes in flight already apply the right idea to one resource each:

- **t58y's removal fix:** `removal_requested_at` on the `team_agents` row, plus a 30-second sweep that finishes due removals.
- **t56k's eager mailbox (#13254):** desired versus actual mailboxes, reconciled every 30 seconds, with typed failure kinds and a status the Mail pane can show.

This design makes that one system for every resource.

## What we borrow, and why

| From | Borrow | Leave |
| --- | --- | --- |
| **Kubernetes controllers** | **Level-triggered:** reconcile desired against observed, not a replay of events, so a missed event is healed by the next pass. **`generation` and `observedGeneration`:** tells "not done yet" from "done for an older request". **Conditions:** a typed status per aspect, with a reason and a last transition time. **Finalizers:** a deletion is a request, and the object leaves only when every owner has released its part. | The watch/informer cache. Our state is a handful of rows per teammate in one database. A sweep over due rows is simpler, and correct on every replica. |
| **Temporal (durable steps)** | Each step (an *activity*) is idempotent, keyed, retried with its own policy, and its result is recorded durably before the next step. Failures are typed as retryable or not. | The workflow engine and its event-history replay. We keep *state* (what is true now), not *history* (how we got here). State is cheap to query for the UI and needs no deterministic replay. |
| **`hosted_runtimes` lifecycle and operator** | <ul><li>The pure `transition(state, event, context) -> (state, effects)`, with facts gathered under the lock in `Context`.</li><li>One transaction per step: row lock, transition, state, outbox effects and timers.</li><li>One worker kind per resource owner.</li><li>Effects run oldest first for each entity.</li><li>Timers are upserted `(entity, kind)` rows; a firing is dropped if the timer was rescheduled.</li><li>Deterministic external idempotency keys (`computer-add:{id}`).</li><li>A generation fence on create-type effects.</li><li>Drift turned into events.</li><li>The shared `backoff`.</li><li>A traceparent stored in the state.</li><li>Observations never reject; only requests may.</li></ul> | <ul><li>One large JSON state, where sub-machines grew as `#[serde(default)]` booleans (`awaiting_agent`, `agent_handed_over`). Resources get typed status rows instead.</li><li>A lease encoded only in `run_after`, so "leased" can't be told from "backing off". We keep a separate lease column.</li></ul> |
| **The rollout operator (#12761) and `image_upgrade`** | <ul><li>A pure planner over a desired row and observed rows, holding nothing between passes, so any replica can run the next pass.</li><li>Outcomes as a closed enum.</li><li>Separate states for *held* (waiting on capacity), *retrying with backoff*, *excluded* and *failed*.</li><li>A guarded start: lock the parent row, then re-check caps.</li><li>Page once through a compare-and-set on `notified_at`.</li><li>A resume watermark.</li><li>A span per unit rich in counts, so the idle path is cheap.</li></ul> | <ul><li>Status derived by folding the attempt history: costly to query and hard to show in the UI.</li><li>`image_upgrade`'s single global lease: teammates reconcile in parallel.</li></ul> |
| **`firecracker_host` reconcile** | Name the finite crash shapes, settle each one explicitly, and skip items another operation holds. | — |
| **`email` mailbox reconcile** | An *unfinished claims* counter as a guard against a poisoned item: one that kills workers repeatedly is parked, not retried forever. | — |
| **muppet maintenance** | Receipts keyed by attempt: trust only evidence from *this* attempt (a fence token). Used for the "agent is up and said hello" signal. | It is a single-machine, file-based fence, not a reconcile model. |
| **Sync cores** (t5hc, `sync-cores.md`) | The core's shape and rules: pure, exhaustive matches, retries as state, effects as data, `Rejected` versus no-op, table tests plus property tests plus simulation. | — |

## Model

### The teammate and its desired state

A new table, `teammate`, holds one row per teammate for its whole life. The row is kept after removal as a tombstone:

```
teammate (
  agent_user_id   PK,
  team_id,
  desired         present | removed,
  generation      bigint,      -- bumped only when desired flips
  requested_by,   requested_at,
  removed_at      nullable,    -- set when every finalizer has released
  traceparent,                 -- the request's trace; every step joins it
  version         bigint       -- for the shell's CAS
)
```

`team_agents` stays the product row: persona, purchase key, `first_online_at`. Removal no longer deletes the record of the removal. The removal's history stays on the tombstone, which t58y's `removal_requested_*` columns can't do because they live on the row the last step deletes.

### The resource catalog

The catalog is a closed enum, `ResourceKind`. Each kind is a typed adapter behind a port with three idempotent operations, plus static facts the core reads:

```rust
trait Resource {
    async fn provision(&self, teammate: &Teammate, key: IdempotencyKey) -> Result<Provisioned, ResourceError>;
    async fn check(&self, teammate: &Teammate) -> Result<Observed, ResourceError>;   // cheap; drift
    async fn release(&self, teammate: &Teammate, key: IdempotencyKey) -> Result<(), ResourceError>;
}
enum ResourceError { Transient(Kind), Quota(QuotaKind), Refused(Kind), Conflict(Kind) }  // closed, typed, no text
```

| Kind | Provision | Check | Release | Needs | Finalizer class |
| --- | --- | --- | --- | --- | --- |
| `Account` | Created inside the invite's own transaction (today's `create_account`), so its row starts `Ready`. | Row exists, not deactivated. | Deactivate (`deactivatedAt`). It is the last step. | — | **last** |
| `Seat` | `teams::add_team_agent` (included seat, roles, channels). | `team_user` with `seat_included`. | `take_back_team_agent`. | `Account` | blocking |
| `Repo` | `agent_git` `ensure` (no token; #13109). | Repo row exists. | `delete_repo` (directory, then row). | `Account` | cleanup |
| `Computer` | `purchase_for_agent` with the purchase key. | `hosted_runtimes` state for the agent. | `request_release`. | `Seat` | blocking, **first** to release |
| `Credentials` | Not provisioned by the reconciler. Enrollment mints the API key and rotates the repo token, and reports it as an observation. | Keys exist for the agent. | `revoke_all` keys; void the repo token. | `Computer` | blocking |
| `Mailbox` | `email_service` ensure, with `create_key` (t56k). | `agent_mailboxes` ready. | Provider delete, then the row. | `Seat` | cleanup |
| `Connections` | Not provisioned; the agent connects them itself. | Count by source. | `connectors::remove_all`. | — | blocking |
| `VaultGrants` | Not provisioned; owners grant them. | Count. | Revoke `password_agent_access`. | — | blocking |
| `CloneTokens` | — | — | Inert once the repo is gone. Listed so the catalog is complete. | — | none |

**Blocking** finalizers must be released before the seat and account go: they are what let the agent act or read. Order: `Computer`, then `Credentials`, `Connections` and `VaultGrants`, then `Seat`, then `Account`.

**Cleanup** finalizers (`Mailbox`, `Repo`) hold nothing the removed agent can use once its seat, keys and computer are gone. Their release keeps retrying after the teammate is `removed`, so a provider outage never leaves a teammate half-removed in the UI. This removes today's "mailbox release is best effort" hole without blocking removal on a third party.

### Per-resource status rows

```
teammate_resource (
  agent_user_id, kind,                 PK
  status           pending | provisioning | ready | held | retrying | failed
                   | release_pending | releasing | released,
  reason           closed enum, nullable  -- e.g. mailbox_limit, provider_unavailable, refused
  generation       bigint                 -- the teammate generation this row last acted for
  attempts         int,
  notified_at      timestamptz,           -- the shell's compare-and-set for page once
  updated_at
)
teammate_effect   (id, agent_user_id, worker, effect jsonb, attempts, run_after,
                   lease_until, lease_holder, unfinished_claims, last_error)
teammate_timer    (agent_user_id, kind, fire_at, PK (agent_user_id, kind))
```

Each `teammate_resource` row is the **condition** for one resource and nothing else: all the UI and alerts need. It is written **only** inside `apply`, under the teammate row lock. Leases, holders and the unfinished-claims counter belong to the outbox row the worker leases, as in `hosted_runtimes`. Timer rows are the single schedule for retries and checks. There is no `next_at` on the resource row, because two schedules drift.

`held` means waiting on a quota or capacity: it does not use up attempts, and it is woken by a capacity signal (below). `retrying` means a transient failure waiting for its timer. `failed` means a refusal that retrying won't fix. It needs a person, and the reason says what.

`teammate` and `teammate_resource` are two storage rows but one value to the core. Under the teammate row lock, the shell loads the teammate row and every resource row for it, builds `TeammateState`, runs `transition`, and writes back the difference.

### The core

The core is the persisted-machine flavour of the sync cores (flavour A). A plan-then-commit planner (flavour C) fences against races too. The persisted machine wins because the teammate's state outlives any request. It has phases, timers and retries, plus per-resource conditions the UI reads, and several writers feed it: an admin's request, enrollment, and the computer's own lifecycle.

```rust
fn transition(state: &TeammateState, input: &Input, context: &Context)
    -> Result<(TeammateState, Vec<Effect>), TransitionError>;
enum TransitionError { Rejected(Rejected), Unexpected(Unexpected) }  // Unexpected: a result for an op that isn't open (a shell bug)

struct TeammateState { desired: Desired, generation: u64, resources: BTreeMap<ResourceKind, ResourceState> }
/// One variant per condition, each carrying only its own data.
enum ResourceState {
    Pending,
    Provisioning { generation: u64, attempt: u32 },
    Held { quota: QuotaKind, since: DateTime<Utc> },
    Retrying { attempt: u32, at: DateTime<Utc> },
    Failed { reason: FailureReason, notified: bool },
    Ready { observed_generation: u64 },
    ReleasePending { after: OpenProvision },   // a provision is open: release once it answers
    Releasing { generation: u64, attempt: u32 },
    Released,
}
enum Input {
    Requested(Request),                                   // invite, remove, retry-now (an admin)
    Succeeded { kind, op: Op, generation, observed: Observed },
    Failed    { kind, op: Op, generation, error: ResourceError },
    Observed  { kind, fact: Observed },                   // check results, enrollment, the computer's lifecycle
    TimerFired { kind: TimerKind, generation: u64 },     // Retry(kind) | Check(kind); stale or duplicate firings are no-ops
    CapacityChanged(QuotaKind),
}
enum Effect { Provision(kind, IdempotencyKey), Release(kind, IdempotencyKey), Check(kind),
              ScheduleTimer { kind: TimerKind, at }, Page(kind, reason), Tombstone }
struct Context { now, quotas: QuotaFacts /* read under the lock */ }
fn invariants(state: &TeammateState) -> Result<(), Broken>;   // the property-test list; debug_assert in apply
```

The core computes idempotency keys itself, because they are deterministic. The shell mints only ids and randomness. The `Resource` port's async functions live in `outbound/`, and the machine file has nothing async. It is added to `rules/ast-grep/rust-pure-machine.yml`. `transition` is one exhaustive `(state, input)` match with no `_` arm.

Rules the core implements (each gets a table test):

1. **Dependencies.** A kind is provisioned only once every kind it needs is `ready`. `Mailbox` and `Repo` need only the account and seat, so they run alongside the computer, which keeps today's parallel invite.
2. **Removal is the finalizer walk.** When `desired = removed`, provisioning stops. A kind whose `Provision` is still open is **never** sent a `Release`: it goes to `ReleasePending` and waits for that provision's `Succeeded` or `Failed`, then releases what exists. Otherwise a provision leased before the removal but run after the release would leave an orphan. This is the one-open-operation-per-kind rule. The walk runs blocking kinds in order and cleanup kinds in parallel. `Tombstone` is emitted when every blocking kind is `released`. Cleanup kinds continue afterwards.
3. **Generation fence.** Every effect carries the generation it was issued for. A stale `Succeeded` (older generation) still records that the resource **exists**, so the walk releases it. It never moves the kind toward `Ready` or starts dependants. A stale `Failed` closes the open operation and nothing more. A removal during an invite therefore neither leaves an orphan nor brings a resource back.

   The generation bumps **only when `desired` flips** between present and removed. An admin's **Retry now** resets attempts or the hold and keeps the generation, so it reuses the same idempotency key and can never cause a second purchase or mailbox.
4. **Retries are state.** On a `Transient` error, the kind becomes `Retrying { attempt + 1, at }`, with `at` from the shared `backoff` (30 s doubling to 1 h, the mailbox's policy), and a `ScheduleTimer` for `at`. `Quota` becomes `held` with no attempt used. `Refused` becomes `failed` with a reason. `Conflict` triggers a `Check`, then a decision from what is observed.
5. **Observations never reject.** Duplicates and stale ones change nothing. Only `Requested` can be `Rejected`, for example removing a teammate that is already removed. A `Succeeded` or `Failed` for an operation that isn't open is `Unexpected`, which means a shell bug. A duplicate of the answer just applied is a no-op.
6. **Paging lives in the core.** The `notified` flag is part of the state, and `Page` is emitted only on the first transition into a pageable condition. The shell's `notified_at` compare-and-set stays as the guard across replicas.
7. **A failed check** is `Failed { op: Check }`. It retries on the check's own timer and never moves a `Ready` kind by itself. Only an `Observed` fact does.
8. **Drift.** For `ready` resources, a low-rate `Check` timer runs: hourly, or on a signal. An `Observed` that contradicts `ready` (a mailbox deleted outside us, a computer released by its lifecycle) moves the kind back to provisioning or forward to released. The core then decides what follows from that fact. For the computer, the failed-first-start policy (release, then remove the teammate) becomes a rule here, replacing `Effect::UndoAgentInvite` and the agents worker.

### The shell

The shell copies `hosted_runtimes`' `outbound/pg/apply.rs`:

- **`apply`:** in one transaction, lock the `teammate` row (`FOR UPDATE`, version CAS), gather `Context` (quota facts), run `transition`, then write the teammate row, the `teammate_resource` rows, the outbox effects and the timers. Effects leave after commit.
- **Effect workers**, one per resource owner. Each leases due **outbox** rows (`teammate_effect`) with `SKIP LOCKED`, oldest first per teammate, using the outbox row's `lease_until` (separate from `run_after`). A worker runs the adapter with a timeout. Then, in one transaction, it deletes the outbox row and applies `Succeeded` or `Failed` through `apply`. A storage outage returns the lease without using an attempt.
- **The sweep:** every 30 s on every replica, like the mailbox loop and t58y's removal sweep. It fires due `teammate_timer` rows (compare-and-delete on `fire_at`, as `hosted_runtimes` does) and reclaims expired outbox leases. LISTEN/NOTIFY wakes it early, and a lost notification costs at most one interval.
- **Ids and keys** are minted in the shell. Idempotency keys are deterministic: `teammate:{agent}:{kind}:{generation}`. That is the provider `create_key` for the mailbox, the purchase key for the computer, and the repo's ensure. A retried effect is the same call.
- **Poison guard.** An outbox claim that never finishes (the worker died) increments that row's `unfinished_claims`. At 3, the shell applies `Failed { error: Unfinished }`, which the core turns into `Failed { reason: unfinished }` and a page.

The computer stays its own machine in `hosted_runtimes`. The teammate machine treats it as a resource. Its lifecycle facts (`Released`, `FailedFirstStart`, `AgentOnline`) arrive as `Observed` inputs through a small port. This is the same cross-machine rule `hosted_runtimes` uses: a timer or outbox row for the other machine, never a second lock.

### Quotas

Quotas are facts read under the lock into `Context.quotas`, not checked by the adapters. The core turns "no room" into `held(quota)`, ordered by the teammate's request time.

| Quota | Fact | Signal that wakes `held` rows |
| --- | --- | --- |
| Mailboxes (5 per team or plan) | Count of `present` mailboxes | Release of a mailbox, or a plan change: `CapacityChanged(Mailbox)` written as a timer for the waiting teammates, as `hosted_runtimes` does for capacity waiters. |
| Proxy pool (#12800) | Pool leases free | A lease released |
| Computer capacity | Already modelled inside `hosted_runtimes`; it surfaces as `Observed(Computer, WaitingForCapacity)`. | — |

### Invite and removal through the reconciler

- **Invite:** one transaction creates the account, the `team_agents` row, the `teammate` row (`present`, generation 1) and the `teammate_resource` rows (`pending`), then `apply(Requested(Invite))`. The request answers at once. The join, purchase, repo and mailbox become effects. The in-memory `Undo` disappears: a failed invite is a `Requested(Remove)` that the machine finishes like any other removal.
- **Remove:** `apply(Requested(Remove))` bumps the generation and sets `desired = removed`. The API answers `Removing`, and the sweep finishes the walk. That is t58y's fix, generalised. "Purchase still confirming" stops being an error: the computer kind simply waits for its observation.

## Status for the UI

The API returns the aggregate and every condition, read from the rows in one query (no N+1, unlike today's list):

```json
{ "status": "setting_up | ready | needs_attention | removing | removed",
  "resources": [ { "kind": "computer", "status": "ready" },
                 { "kind": "mailbox", "status": "held", "reason": "mailbox_limit", "retryAt": "…" },
                 { "kind": "access", "status": "ready" } ] }
```

- **Aggregate:**
  - `needs_attention` if any blocking or desired resource is `failed`, or `held` past an SLA;
  - `setting_up` until every desired resource is `ready` and the agent has reported online;
  - `removing` while finalizers run;
  - `removed` once tombstoned.
- **Side panel:** the Computer, Mail and Access panes each show their condition and its reason in plain words ("Waiting for a mailbox: your team has 5 of 5", "Retrying at 14:05"), with **Retry now** for `failed`. Retry now is `Requested(Retry(kind))`, an admin action.
- **Members:** one label from the aggregate, including "Removing" and "Finish removing" (t58y's UI fits unchanged).

## Observability

- **`teammate.transition`:** one span per `apply`, with tags only and no payloads: the input tag, `kinds` touched, `from`/`to` per kind, effect tags, `rejected` or `unexpected`, `agent_user_id` (opaque) and `team_id`.
- **`teammate.resource.{provision,release,check}`:** one span per effect, with `kind`, `attempt`, `generation`, `outcome`, `error_kind` and `quota`. These spans are children of the stored `traceparent`, so an invite's whole setup is one trace. That extends today's setup trace, which already joins the computer's.
- **`teammate.sweep`:** one span per pass, with counts (due, leased, held, failed, parked), so the idle path stays cheap.
- **Counters:** `teammate.resource.outcome{kind,op,outcome}` and `teammate.resource.held{quota}`.
- **Page once:** when a kind exhausts its attempts, is parked, or is held past its SLA. A compare-and-set on `notified_at` makes it exactly one page, as in the rollout operator.
- No error text, prompts or personal data in any field (CS-55).

## Tests

1. **Table tests** in `teammate_machine/test.rs`: one literal `(state, input, context)` → `(state, effects)` per rule above. No tokio, no fakes. These include:
   - a removal while a provision is open (`ReleasePending`, then the release after `Succeeded`);
   - a stale `Succeeded` that records existence and is then released;
   - Retry now keeping the generation and key;
   - a stale `TimerFired` as a no-op;
   - an `Unexpected` answer.
2. **Property tests** over random inputs, clocks and fault mixes, asserting invariants after every step:
   - no `Seat` or `Account` release while a blocking kind is not `released`;
   - no `Provision` once `desired = removed`;
   - at most one effect in flight per kind;
   - generations are monotone, and a stale result never changes a kind;
   - `held` uses no attempts;
   - under bounded faults, every kind ends `ready`, `released`, or `failed` with a reason;
   - determinism over whole runs: the same `(input, context)` sequence gives the same states and effects.
3. **Deterministic simulation:** the core plus a simulated shell over fake adapters with injected faults (transient, quota, refusal, duplicate delivery, lost acknowledgement), crashes between commit and effect, and a virtual clock. It includes a provision that is leased before a removal and runs after it, which must leave no orphan. Seeded and replayable. `label_write_sim` is the template.
4. **Fault-injection shell tests** (`sqlx::test`, real `apply`, outbox and sweep, fake adapters):
   - **Interrupted invite:** stop after the invite transaction, after the purchase effect committed but before it ran, and after it ran but before its result was applied. Each run converges to `ready` after sweeps.
   - **Interrupted remove (Pickle 1916):** stop after `Computer` released. The sweep finishes the walk with no client action.
   - **Removal racing an invite:** remove arrives while the mailbox provision is in flight. The mailbox ends released, and the stale success is ignored.
   - **Quota:** the sixth mailbox is `held`, then provisioned when one is released.
5. **Replay tests:** recorded `(input, context)` logs from incidents (Pickle 1916, Joe) as insta snapshots.

## Migration, in small PRs

Each step moves one area over completely. There is no flag and no legacy path: teammates have no users. Existing rows are backfilled once.

1. **Land now:** t58y's removal fix and t56k's eager mailbox (#13254), as they are. They fix live bugs, and both map one-to-one onto this design.
2. **Schema and backfill:** create `teammate` and `teammate_resource`, backfilled from today's facts. Nothing reads them yet, apart from a status endpoint used to compare with today's roster.
3. **Pure core and tests:** the machine, its table and property tests, and the simulation. Not wired in, and reviewable on its own as the pure-machine PR. The code shape follows `crates/agent_harness/src/domain/service/worker.rs` (t5hc's role model).
4. **Shell, with the mailbox first:** `apply`, a worker and the sweep, driving only `Mailbox`. t56k's `agent_mailbox_provisioning` backoff rows become `teammate_resource` rows, and its loop's "desired = seated" becomes `teammate.desired`. The email-side loop stays only as the adapter.
5. **Removal:** t58y's `request_removal` becomes `Requested(Remove)`, and the sweep finishes the walk. The fixed sequence in `removal.rs` is deleted. Cleanup kinds outlive the tombstone.
6. **Invite:** the invite writes `desired = present` and returns. Join, purchase, repo and mailbox become effects, and the in-memory `Undo` is deleted. Invite latency drops to one transaction.
7. **Computer observations:** `hosted_runtimes` reports `Released`, `FailedFirstStart` and `AgentOnline` as observations. `Effect::UndoAgentInvite`, the `agents` worker kind and `COMPUTERS_AGENT_EFFECTS` are retired.
8. **Status API and UI:** per-resource conditions in the side panel (Computer, Mail, Access), the aggregate in Members and the DM chip. The roster's N+1 is removed.
9. **Drift checks and alerts:** hourly `Check` timers, page-once, and a dashboard by kind and outcome.

## Open decisions for Wolf

1. **The account on removal:** keep deactivating it (as today, so history and authorship stay attributable) or delete it after a grace period?
2. **Cleanup kinds outliving the tombstone:** is "removed" in the UI acceptable while a provider inbox is still being deleted in the background? The status endpoint would still show it.
3. **Failed first start:** remove the teammate (today's undo), or keep it with a "Computer failed" condition and **Retry**?
4. **Quota SLAs:** how long `held` may last before the teammate shows "needs attention" and pages (proposed: 10 minutes for mailboxes, 30 for computers).
5. **Where the machine lives:** in `team_agents`, which owns the teammate (proposed), or in a new `teammates` crate if `team_agents` becomes too broad.
