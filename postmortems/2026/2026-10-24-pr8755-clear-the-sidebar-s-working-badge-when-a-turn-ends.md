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
source: backfilled
---

# fix(agents): clear the sidebar's Working badge when a turn ends

[#8755](https://github.com/macro-inc/macro/pull/8755), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

The agent sidebar can still show **Working** after a session's last turn has ended, and it often never shows Working at all while a turn is running. The row's state comes from the Soup list row's `turnState`. That list was not kept current when a turn started or ended.

There were three separate gaps:

- **REST lists were never refreshed.** `agent_session_updated` calls `refreshSoupEntities`, which looks for the lists holding the session by partial-matching the query keys normy returns. Normy passes keys through JSON. A flat AST list's key (`['soup', 'astItems', params, body, groupBy, transport]`) has `undefined` `groupBy`/`transport` slots, and those come back as `null`. So the agent sidebar, like every flat AST list, never matched. It only reloaded when something unrelated invalidated Soup, such as the `agent_session_settled` notification or focus.
- **REST reads hit a lagging replica.** With the match fixed, the sidebar refetched about 150 ms after the event on dev and still received the row from before the change. That read replica is how a finished turn can leave Working behind.
- **GraphQL Soup lists had no update path.** #6891 stopped agent-session updates from refetching every GraphQL Soup list (the refresh storm). That left GraphQL lists with nothing to tell them a session changed.

## Fix

- **Hash matching.** `refreshSoupEntities` matches dependent lists by query hash. `invalidateSoupEntity` and `updateSoupEntity` already do this for the same reason.
- **Primary read after the refetch.** After the REST list refetch, `refreshAgentSessionLists` reads each changed session's row once through the primary-backed `user.agentSession` field, using the new `AgentSessionRow` query:
  - Under GraphQL Soup, the read writes the shared normalized record, so every list row updates without a list refetch.
  - For REST, the read hydrates the normy entity through the new non-cancelling `hydrateSoupEntity`, so every REST list holding the session updates.
  - The read only runs for a session some list holds.
  - It runs after the replica-backed refetch, so the committed state lands last.
- **Shared fragment.** The list's agent-session fields move into a `SoupAgentSessionFields` fragment, so the row query selects exactly what the lists select. It leaves out `frecencyScore`: a single-session read carries none, and the read would otherwise overwrite the list's score.
- **Shared mapper.** The agent-session branch of `mapGraphqlSoupItem` becomes `mapGraphqlAgentSessionRow` so both paths map the row the same way.
- **Tracing.** Each pass runs in an `agent_session.lists_refresh` span (session ids, count, attempt). It has child spans for the REST refetch (`agent_session.lists_refetch`) and for each primary read (`agent_session.row_read`, with the session id, the turn state the primary returned, and whether a REST row was hydrated). A stale-row report can be followed from its trace.
- **Retry ordering.** Row reads all settle before a failure triggers the retry, so a late read can't land after the retry's newer one.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/agent-session/list-sync.test.ts`
- `apps/web/src/lib/queries/soup/refresh.test.ts`

## Prior art

_not recorded_
