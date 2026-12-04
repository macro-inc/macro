---
pr: 8504
title: "fix(email): recover first-use offline drafts in discovery"
date: 2026-10-27
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/block-email/component/Block.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.tsx"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-thread/queries/offline-reply.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-entities.ts"
  - "apps/web/src/lib/queries/email/local-draft-source.ts"
  - "apps/web/src/lib/queries/email/mail-accounts.ts"
  - "apps/web/src/lib/queries/email/quick-access.ts"
  - "apps/web/src/lib/queries/email/settings.test.ts"
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): recover first-use offline drafts in discovery

[#8504](https://github.com/macro-inc/macro/pull/8504), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

A first-use offline email composer can save its text locally before sender metadata is available. Without a queued GraphQL save, that working copy has no thread/search record and disappears from the current Drafts view and mobile name search after closing the composer.

Addresses [MACRO-3950](https://macro.com/app/tasks/01a16060-6455-76e5-a0d6-3f6dfaf11799).

## Fix

- Warm the durable sending-account catalog alongside authenticated GraphQL backfill, before the first composer opens.
- Reuse account-scoped working-copy recovery in the current Mail Drafts/search and mobile email Quick Access. Preserve inbox, alias, and facet filters, show local rows while remote discovery is pending, and prefer current local subjects over stale cached copies.
- Report a failed server save of a locally saved draft as "Draft could not be synced" rather than "Failed to save draft"; saving itself stays silent. Reopen never-confirmed standalone working copies even when a server lookup returns 404, without marking temporary IDs read or overriding confirmed deletion and access errors.
- Cover first-use discovery, offline reopening without a server thread, sender-catalog persistence, and retirement after synchronization. Update Mail and cache guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx`
- `apps/web/src/features/email-thread/queries/offline-reply.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/graphql-cache/host/tauri-host.test.ts`
- `apps/web/src/lib/queries/email/settings.test.ts`
- `apps/web/src/lib/queries/soup/backfill.test.tsx`

## Prior art

_not recorded_
