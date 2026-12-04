---
pr: 8755
title: "fix(agents): clear the sidebar's Working badge when a turn ends"
date: 2026-10-24
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/agent-session/list-sync.test.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/index.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/queries/soup/refresh.test.ts"
  - "apps/web/src/lib/queries/soup/refresh.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/agent-session-row.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): clear the sidebar's Working badge when a turn ends

[#8755](https://github.com/macro-inc/macro/pull/8755), merged 2026-10-24.

## Symptom

The agent sidebar could keep the Working badge after a turn ended or miss it while a turn ran.

## Root cause

JSON round-tripping normalized query keys changed undefined slots to null, preventing REST list matching. Replica reads could lag, and GraphQL lists had no direct row refresh.

## Fix

`refreshSoupEntities` matches by query hash. `list-sync.ts` follows the list refetch with a primary-backed session row read and hydrates the REST or GraphQL cache entry.

## How it was found

Dev tracing showed the refetch could receive the pre-change row shortly after the session update.

## Prevention

`apps/web/src/lib/queries/agent-session/list-sync.test.ts` and `apps/web/src/lib/queries/soup/refresh.test.ts` cover scoped row refresh and hash matching.

## Prior art

- [#6891](https://github.com/macro-inc/macro/pull/6891): removed the broad GraphQL list refresh, leaving a gap for agent-session row updates.
