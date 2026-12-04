---
pr: 9161
title: "fix(cache): hand the database over while the old build is draining"
date: 2026-10-30
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/email-compose/components/draft-sync-status.tsx"
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/startup.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(cache): hand the database over while the old build is draining

[#9161](https://github.com/macro-inc/macro/pull/9161), merged 2026-10-30.

## Symptom

Opening a newer web build could disable its cache for the tab's lifetime and prevent email draft saves or deletes.

## Root cause

Opening the new tab hid the old owner, which entered drain. Its coordinator answered handoff requests only while active, so the new tab failed closed after a one-second timeout.

## Fix

The old coordinator yields during drain and completes the transfer when safe. The new coordinator retries, and cache recovery can handle the handoff-blocked result.

## How it was found

Production telemetry showed a spike in handoff timeouts after cache parking shipped.

## Prevention

`apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts`, `coordinator-router.test.ts`, and `apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts` cover handoff and recovery.

## Prior art

- [#8825](https://github.com/macro-inc/macro/pull/8825): Introduced cache parking when the owner tab is hidden.
- [#7140](https://github.com/macro-inc/macro/pull/7140): Addressed cache worker disposal during an upgrade.
