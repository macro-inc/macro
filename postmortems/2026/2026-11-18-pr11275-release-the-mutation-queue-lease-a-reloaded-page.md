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
source: enriched
---

# fix(graphql-cache): release the mutation queue lease a reloaded page left behind

[#11275](https://github.com/macro-inc/macro/pull/11275), merged 2026-11-18.

## Symptom

Reloading while a queued GraphQL mutation was in flight could block later email mutations such as Mark done.

## Root cause

The departed page's owner kept its lease on the FIFO queue head, and the replacement page used a new owner.

## Fix

Hold a Web Lock for each live queue owner and release it on page hide. After the lock becomes available and a short grace period passes, recheck the queue head and defer the old claim using its owner and generation.

## How it was found

An email end-to-end test reproduced the blocked Mark done action after reloading mid-mark-read.

## Prevention

Add owner lifecycle, release and telemetry tests in `graphql-cache/exchange/mutation-queue-owner.test.ts`, `mutation-queue-runner.test.ts` and `mutation-queue-telemetry.test.ts`.

## Prior art

None found.
