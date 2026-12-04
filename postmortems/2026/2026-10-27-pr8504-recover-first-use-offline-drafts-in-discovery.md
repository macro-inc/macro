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
source: enriched
---

# fix(email): recover first-use offline drafts in discovery

[#8504](https://github.com/macro-inc/macro/pull/8504), merged 2026-10-27.

## Symptom

A first offline email draft could disappear from Drafts and mobile name search after the composer closed.

## Root cause

The composer could save locally before sender metadata was available. Without an enqueued GraphQL save, discovery lacked a thread or search record for the working copy.

## Fix

Authenticated backfill warms the durable sender catalog. Mail and Quick Access merge in account-scoped working copies, and `EmailThreadLoadGate.tsx` lets the composer reopen a never-confirmed local copy.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx`, `apps/web/src/features/email-view/queries/use-email-query.test.ts`, and `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts` cover local reopening and discovery.

## Prior art

None found.
