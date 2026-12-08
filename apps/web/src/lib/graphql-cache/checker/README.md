# Cache handover checker

Runs the real browser cache, over a simulated browser, through every schedule
of a fault, and checks that no page loses its cache and no queued write is lost.

Real: `createWorkerCacheHost`, `createRetirableCacheHost`,
`CacheCoordinatorPageAdapter`, `CoordinatorRouter` (with `CoordinatorCore` and
`CoordinatorHandoff`), the coordinator and engine worker runtimes, and
`createCacheRecovery`. Stand-ins: the browser (`sim.ts`), the WASM engine and
OPFS (`fake-engine.ts`), and how `graphql-soup.ts` builds, drops and restarts
its host (`Page` in `world.ts`; keep the two the same).

| File | Holds |
| --- | --- |
| `sim.ts` | Contexts, message delivery, Web Locks, BroadcastChannel, timers and the clock. Nothing happens unless the checker says so. |
| `world.ts` | Pages, coordinators and engine workers on the sim; the faults. |
| `properties.ts` | What must hold, S1–S8 and L4 (how long a visible page waits for a read or a draft) over the run, and L1–L3 after it. |
| `explore.ts` | Runs one schedule, every schedule within a bound, or a script. |
| `scenarios.ts` | The scenarios with their bounds, and the scripts. |
| `known-violations.ts` | What is known to break, and why: a head sent from a tab that stays frozen past the handover wait, or that is frozen as it is elected to keep an engine for the head, one out when the owner's engine crashes just as a newer build opens, and a draft already sent to a coordinator that stops running code. |
| `checks.ts` | The checks, and `EXPLORED_PARTS`: which test file explores which scenario. |
| `handover-explore-<n>.checker.test.ts` | Explores one part of the scenarios, so the parts run in parallel. |
| `handover.checker.test.ts` | Runs the scripts, compares with the known violations, and checks that every scenario is in exactly one part. |
| `handover-plants.checker.test.ts` | Breaks the real code on purpose; the checker must notice. |
| `handover-timing.checker.test.ts` | The longest a visible tab waits for an engine when the owner hides, is frozen, killed, or its engine dies, against what a visible-tab takeover waits for the same fault. |

## What a run does

Open the pages and give each a draft and a read at once. Deliver messages and
fire timers for 60 virtual seconds, injecting faults. Then faults stop: every
page that is not frozen comes online and is shown, six minutes pass (longer than
any timeout in the cache; a stretch of nothing but answered heartbeats is
skipped, so a fault in one of those heartbeats goes unseen), and each page makes
one more draft and read. The properties are checked last.

A script can have a page make a draft once its host is ready (`{ draft: page }`).
It can also have a page send the head of the queue (`{ send: page }`):
claim it, wait `SERVER_MS` (or the step's `serverMs`) for the server, and
commit, roll back or defer it (`settle`) through the host it claimed it from,
as the queue runner does. The fake engine keeps the claim's lease, writes a
settlement only under it, and records each lease it wrote for; S7 compares
that with what the host answered, and S8 catches a head still queued, or sent
again, after an answer that was not a deferral. The fake engine's enqueue
claims nothing and its leases do not expire, so a head an enqueue claims
during the wait is covered by the coordinator's unit tests only. The explored
scenarios send nothing.

A scenario or script names its browser (`browser`, Chromium unless given).
Chromium fires `freeze` before freezing a page and `resume` after; Gecko and
WebKit freeze it without a word. The coordinator keeps a lone hidden owner
(`HIDDEN_OWNER_IDLE_MS`) except in WebKit and in Gecko on Android. Desktop
Gecko does not freeze background pages, but the checker lets it, so a kept
owner frozen without a word is covered too. The one-fault scenarios and the scripts with an owner frozen
before its drain ends run once per browser. An owner that heard `freeze` joins
anew when it thaws and tells its page the queue may be gone, since it cannot
know what happened meanwhile; S3 excuses that one tell, on that page only.

## What a bound covers

`maxFaults` faults, each at any step, startup included, and `maxDelays` delays: a
message delivered before an older one on another channel or, in a scenario with
`late`, the oldest one held back until one of the armed timers is due, whether
that timer fires or is cleared first. Answers
to lock requests are messages too. Otherwise the oldest message goes first, and
timers fire only when no message is waiting.

A schedule is skipped when it reaches a state (`World.signature`) already
explored with as much budget and time left: every context has handled the same
events in the same order, with the same messages, locks and databases, and as
long to go on every armed timer. The heartbeats a context handled are left out,
which is the one approximation; the deep run repeats the scenarios with a single fault or delay with `prune: false`, and both
must find the same.
Reaching `maxRuns` or a step cap fails the test.

## Run it

From `apps/web`:

```sh
bunx vitest run src/lib/graphql-cache/checker
HANDOVER_CHECKER_DEEP=1 bunx vitest run src/lib/graphql-cache/checker   # hours
HANDOVER_CHECKER_REPORT=/tmp/handover bunx vitest run src/lib/graphql-cache/checker  # an existing directory
```

A new scenario goes in a part of `EXPLORED_PARTS` that stays near a minute;
add a part file when none has room. The web Vitest config runs
`*.checker.test.ts` files first and deals them round-robin across CI's test
shards, so a part's shard follows from its number (see the comment on
`EXPLORED_PARTS`).

The report (one JSON file per exploration part, `explore-<n>.json`, and
`scripts.json`) has every violation with a shortest schedule that shows it and the
choices `runSchedule` replays it from.

## When it fails

- **A violation that is not known.** The change broke the handover, or let a
  schedule through that nobody had looked at. Fix it; don't list it.
- **A known violation its scripts no longer find** (entries without `deep`).
  The change fixed it: delete its entry.

The exploration parts run in separate files and can't see each other's
findings, so the scripts are what prove a known violation is still there: give
every entry that isn't `deep` a script that shows it. A `deep` entry is checked
by hand, from the report of
`HANDOVER_CHECKER_DEEP=1 HANDOVER_CHECKER_REPORT=/tmp/handover bunx vitest run src/lib/graphql-cache/checker`
(the directory must exist).

A violation is known when an entry has the same symptom and no more faults. A
fault is named with whether it hit a page with an engine (`owner`) and counted
as often as it happened, but a listed symptom still hides the same symptom under
more faults until it is fixed. The report leaves those out too.
A test that stays red on an unrelated edit means `Page` or the fake engine no
longer matches the code it stands for.

## What it does not cover

The account and generation fences around a session, Safari's and Firefox's own
timing, the WASM engine and real OPFS, the native host, the queue runner itself
(scripts stand in for it), requests the handover does not depend on, and more tabs, faults or delays than the bound. An end of a
whole browser process takes the page and its build's coordinator
(`crash-process`), not other pages of that process. A coordinator's name that
answers nobody (`lose-coordinator`) does so until every page of its build closes,
and a name nobody used before always answers. A frozen page that keeps the owner
lock is let off: L1 and L2 excuse the other pages until it thaws or ends, since
nothing may take its files from it. Two scripts prove that they recover then. A
database is read whole or not at all when its queue is copied out of it,
and the copy always can be; the engine's own tests cover the rest
(`crates/local_cache/cache_wasm/src/shell/test/queue_salvage.rs`). A freed lock has
its next holder at once, and only the news of it can be late; one message at a
time is held back.
