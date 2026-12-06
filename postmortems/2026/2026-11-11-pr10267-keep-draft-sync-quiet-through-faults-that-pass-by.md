---
pr: 10267
title: "fix(email): keep draft sync quiet through faults that pass by themselves"
date: 2026-11-11
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-compose/browser-test/fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/sync-status-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/sync-status.browser.e2e.ts"
  - "apps/web/src/features/email-compose/components/draft-sync-status.tsx"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-compose/views/draft-sync-banner.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/queries/email/draft-sync.fuzz.test.ts"
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-queue.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-server.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-shared.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-world.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep draft sync quiet through faults that pass by themselves

[#10267](https://github.com/macro-inc/macro/pull/10267), merged 2026-11-11.

## Symptom

Drafts could show failure banners during brief storage restarts or retryable server faults. A successful retry could also leave its banner visible.

## Root cause

`draft-sync-status.ts` treated transient cache unavailability as actionable, and `DraftSyncStatus` read a conditional accessor that could throw during banner removal. Draft writes treated `INTERNAL` as terminal immediately.

## Fix

Draft mutations retry `INTERNAL` twice, and the draft status delays UI for temporary cache restarts. `draft-sync-status.tsx` reads current state directly, letting recovered banners unmount cleanly.

## How it was found

Recent draft failures followed database pool timeouts, and telemetry showed most cache restarts finished within four seconds.

## Prevention

`apps/web/src/features/email-compose/browser-test/sync-status.browser.e2e.ts`, `apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts`, and `draft-sync.fuzz.test.ts` exercise the sync flow, including recovery.

## Prior art

None found.
