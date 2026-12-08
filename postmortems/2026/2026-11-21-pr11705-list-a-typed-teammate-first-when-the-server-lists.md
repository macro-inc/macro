---
pr: 11705
title: "fix(people): list a typed teammate first when the server lists people"
date: 2026-11-21
area: "people"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.ts"
  - "apps/web/src/lib/queries/contacts/directory-list.test.tsx"
  - "apps/web/src/lib/queries/contacts/directory-list.ts"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
  - "apps/web/src/lib/queries/contacts/directory.test.ts"
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "apps/web/src/lib/queries/contacts/filter-source.ts"
  - "apps/web/src/lib/queries/contacts/recipient-source.ts"
  - "apps/web/src/lib/queries/contacts/recipient-window.test.tsx"
  - "apps/web/src/lib/queries/contacts/recipient-window.ts"
  - "apps/web/src/lib/queries/contacts/use-directory.ts"
  - "apps/web/src/lib/queries/team/roster.test.tsx"
  - "apps/web/src/lib/queries/team/roster.ts"
  - "crates/client/cache-core/src/people/ranking.rs"
  - "docs/agent-guide/observability.md"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(people): list a typed teammate first when the server lists people

[#11705](https://github.com/macro-inc/macro/pull/11705), merged 2026-11-21.

## Symptom

Without a usable local cache, a typed teammate could be buried in the recipient or mention suggestions.

## Root cause

Server fallback search returned unranked matches in contact-ID order and stopped after scanning a bounded directory range.

## Fix

The contact fallback combines server name matches and direct identity or team-roster lookups. The browser classifies exact and prefix matches before placing lower-ranked rows.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/contacts/directory.test.ts`, `directory-list.test.tsx`, `recipient-window.test.tsx`, and `apps/web/src/lib/core/context/quickAccess/person-list.test.tsx` cover ranking and fallback.

## Prior art

- [#10876](https://github.com/macro-inc/macro/pull/10876): Enabled server contacts for tabs without a usable cache.
- [#11676](https://github.com/macro-inc/macro/pull/11676): Used server fallback for mentions when the cache does not answer.
