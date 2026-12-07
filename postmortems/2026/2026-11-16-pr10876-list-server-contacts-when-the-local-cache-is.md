---
pr: 10876
title: "fix(contacts): list server contacts when the local cache is unusable"
date: 2026-11-16
area: "contacts"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/graphql-cache/host/browser-support.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/rollout-policy.test.ts"
  - "apps/web/src/lib/graphql-cache/rollout-policy.ts"
  - "apps/web/src/lib/graphql-cache/rollout.test.ts"
  - "apps/web/src/lib/graphql-cache/rollout.ts"
  - "apps/web/src/lib/queries/calendar/graphql/flag.ts"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
  - "apps/web/src/lib/queries/contacts/directory.test.ts"
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/search.md"
  - "docs/design/contact-name-search-proposal.md"
severity: user-facing
source: enriched
---

# fix(contacts): list server contacts when the local cache is unusable

[#10876](https://github.com/macro-inc/macro/pull/10876), merged 2026-11-16.

## Symptom

People suggestions stayed unavailable when the browser tab had no usable local GraphQL cache.

## Root cause

Pickers depended only on the local cache. The rollout could report enabled on unsupported browsers, and the host getter could return disabled hosts.

## Fix

Use the server contacts directory when online without a usable local cache, and retain the selected source in paging cursors. Reject unsupported rollout and disabled host states.

## How it was found

_not recorded_

## Prevention

Cover directory fallback in `apps/web/src/lib/queries/contacts/directory.test.ts` and host availability in the GraphQL cache rollout tests.

## Prior art

None found.
