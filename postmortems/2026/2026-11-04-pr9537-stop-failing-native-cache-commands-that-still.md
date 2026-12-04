---
pr: 9537
title: "fix(graphql-cache): stop failing native cache commands that still commit"
date: 2026-11-04
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): stop failing native cache commands that still commit

[#9537](https://github.com/macro-inc/macro/pull/9537), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

The desktop app's GraphQL cache logs a rising number of `graphql cache ipc timeout` errors: about 580 in a day, mostly `graphql_cache_write`, then `graphql_cache_watch`, `graphql_cache_hydrate`, `graphql_cache_delete_records` and `graphql_cache_commit_optimistic_write`. They come from a few long-lived macOS sessions. The native engine is not stuck. Requests sent right after a burst complete in milliseconds, and the bursts clear on their own.

Two faults in `tauri-host.ts` cause the errors:

- **Mutating commands had a deadline they could not enforce.** Every command except optimistic enqueue raced a 10-second timer from the moment the page sent it. Tauri cannot cancel a command, and the engine runs commands one at a time. So a write, hydration, delete or queue settlement that timed out still committed: the host lost its outcome and reported a failure. Callers then act on that failure:
  - The mutation queue runner treats a timed-out commit as an unconfirmed acknowledgement and holds later queued edits for its five-minute lease.
  - Query writes drop their dependency registration and refetch, which adds work to the same engine queue.
  - A logout `clear` that times out rotates the cache scope. The native engine, still running with the old scope, then refuses the new one with `graphql cache scope mismatch`.

  The browser worker host has waited for mutating requests since [#4917](https://github.com/macro-inc/macro/pull/4917). The Tauri host never adopted that contract.
- **The timer counted time when the page itself was stalled.** In sampled traces, every timed-out request fired 19 to 96 seconds past its 10-second deadline, together with the other requests in flight. In one case, a write, two entity filters and an optimistic commit started in the same second after a document booted. All four "timed out" after 29 seconds, during which the page started no other work. Requests made right after all succeeded. When an occluded or napping window, or a long task, stops the page from running, the overdue timer runs before the engine's already-sent answer is processed. About 40% of the logged timeouts arrive in these same-instant clusters, up to 16 at once.

## Fix

```
before  every command but enqueue:  send ──10 s of wall clock──► reject
        page stalls 20 s:           timer runs first ─► reject, answer already queued

after   reads and init:             send ──10 s the page ran on time──► reject
                                    timer > 1 s late ─► new window, answer is processed next
        everything else:            wait for the engine's answer (as worker-host does)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/host/tauri-host.test.ts`

## Prior art

_not recorded_
