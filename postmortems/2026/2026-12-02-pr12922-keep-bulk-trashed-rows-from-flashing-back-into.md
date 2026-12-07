---
pr: 12922
title: "fix(email): keep bulk-trashed rows from flashing back into the inbox"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "apps/web/src/lib/queries/email/trash-visibility.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-mailbox-effects-exchange.ts"
severity: user-facing
source: enriched
---

# fix(email): keep bulk-trashed rows from flashing back into the inbox

[#12922](https://github.com/macro-inc/macro/pull/12922), merged 2026-12-02.

## Symptom

Bulk-trashed threads could briefly reappear in Mail after the mutation settled.

## Root cause

The previous trash hold ended immediately at settlement, allowing a stale in-flight or replica-backed inbox page to show the old rows.

## Fix

`trash-visibility.ts` keeps affected threads hidden during the write and for 30 seconds after commit. GraphQL Soup reads consult that account-scoped hold.

## How it was found

In development, two of seven bulk trash attempts showed the affected rows again briefly.

## Prevention

`apps/web/src/lib/queries/soup/graphql/items.test.ts` covers trash visibility.

## Prior art

None found.
