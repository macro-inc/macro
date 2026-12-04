---
pr: 11963
title: "fix(email): open emails without waiting on an unresponsive local cache"
date: 2026-11-24
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/Block.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/observability.md"
severity: user-facing
source: enriched
---

# fix(email): open emails without waiting on an unresponsive local cache

[#11963](https://github.com/macro-inc/macro/pull/11963), merged 2026-11-24.

## Symptom

Opening an email thread could show a loading logo until an unresponsive local cache recovered even though the server was available.

## Root cause

The draft-identity lookup blocked thread reads until its long timeout, then selected cache-only. New lookups also discarded earlier in-flight results under frequent cache updates.

## Fix

`graphql/thread.ts` uses a one-second deadline and falls back to an unpersisted network read while identity is unknown. Results can apply unless a newer result has already applied, and the email views trace identity loading.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/email/graphql/thread.test.ts` covers fallback and lookup ordering.

## Prior art

- [#8504](https://github.com/macro-inc/macro/pull/8504): Earlier local draft discovery work that depends on identifying unsynced threads.
