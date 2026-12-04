---
pr: 11275
title: "fix(graphql-cache): release the mutation queue lease a reloaded page left behind"
date: 2026-11-18
area: "graphql-cache"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-telemetry.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-telemetry.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/host/types.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/thread.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ways-thread-phone.spec.ts"
  - "apps/web/tests/email-e2e/ways-thread-state.spec.ts"
  - "crates/client/cache-core/src/queue.rs"
  - "crates/client/cache-core/tests/optimistic.rs"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): release the mutation queue lease a reloaded page left behind

[#11275](https://github.com/macro-inc/macro/pull/11275), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A page that reloads or closes while a queued GraphQL mutation is in flight never settles its claim on the durable mutation queue. The claim leases the queue head for five minutes (`QUEUE_LEASE_MS`), the queue runs strictly in order, and the next page uses a new lease owner, so every later mutation waits behind the dead claim. In mail, opening a thread sends its mark read through the queue; reloading at that moment left Mark done, read/unread and other thread actions showing their toast while the provider kept the old state for up to five minutes.

The email end-to-end test for this (an Outlook inbox: open a thread, reload while its mark read is unanswered, then Mark done) failed at its own assertion in 60 of 96 runs on `main`, and passed in all 96 runs with this change. The runs that pass on `main` are those where the reloading page puts its claim back before it goes.

## Fix

Each page holds a Web Lock named after its lease owner while it is shown and lets it go on `pagehide`. When a drain finds the head held, the runner inspects the queue, and if the head's lease belongs to another page's live owner it requests that owner's lock. The request is granted only once that page has been hidden or gone. The runner waits one more second, looks at the head again, releases the claim that owner holds on it then by deferring it with the holder's own owner and generation, and drains at once.

```
page A (reloaded away)              page B (after reload)
claims head as exchange-live:A:0    claim_next_mutation -> none (head leased)
holds lock owner:exchange-live:A:0  inspect -> head lease {owner A:0, gen 4}
  ... pagehide, lock let go ...     locks.request(owner:exchange-live:A:0) granted
                                    wait 1s, inspect -> head still {A:0, gen 4}
                                    defer(head, {A:0, 4}) -> lease cleared
                                    drain -> claims head as exchange-live:B:0, sends it
```

Only claims made while the page holds its lock use the `exchange-live:` prefix. Claims made before the lock is granted, while the page is hidden, without Web Locks, or by bundles from before this change keep the `exchange:` prefix and their full lease: nothing says whether that page is still sending. A page restored from the back/forward cache holds a new owner (`exchange-live:<client>:<n+1>`), because others may already have released claims made under the old one, and it sends a claim only while it still holds the owner the claim was made under.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/mutation-queue-telemetry.test.ts`
- `apps/web/tests/email-e2e/ledger/manifest/thread.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ways-thread-phone.spec.ts`
- `apps/web/tests/email-e2e/ways-thread-state.spec.ts`
- `crates/client/cache-core/tests/optimistic.rs`

## Prior art

_not recorded_
