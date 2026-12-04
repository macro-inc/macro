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
source: backfilled
---

# fix(contacts): list server contacts when the local cache is unusable

[#10876](https://github.com/macro-inc/macro/pull/10876), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

People suggestions in pickers (calendar guests, assignees, recipients) read
only from the tab's local GraphQL cache. When a tab has no usable cache, the
picker shows "Options unavailable" and never recovers. A tab can lose its
cache in these ways:

- a newer build opened in another tab supersedes it;
- the browser lacks the APIs the cache worker needs;
- the host is retired or disabled.

Two cache-host bugs made this worse:

- **Unsupported browsers were treated as enabled.** The rollout policy counted
  the cache as on, the host was a disabled no-op, and every cache-backed
  surface waited on a cache that never fills.
- **Disabled hosts were handed out.** `getGraphqlSoupCacheHost` returned
  disabled hosts, so each caller had to re-check `.disabled`, and some did not.

## Fix

```
picker page request
  ├─ server cursor? ───────────────────────────► server page
  ├─ usable local cache? ── yes ──► local page (unchanged)
  └─ no ── online? ── yes ──► user.contacts(limit, after, search)
                    └─ no ──► ContactDirectoryUnavailableError (recovers on cache change)
```

A page's cursor records where the page came from, so paging stays on one
source.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/graphql-cache/rollout-policy.test.ts`
- `apps/web/src/lib/graphql-cache/rollout.test.ts`
- `apps/web/src/lib/queries/contacts/directory.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
