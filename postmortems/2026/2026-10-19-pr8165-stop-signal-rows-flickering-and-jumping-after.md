---
pr: 8165
title: "fix(email): stop Signal rows flickering and jumping after mark done"
date: 2026-10-19
area: "email"
crates:
  - "complete_graph"
  - "email"
  - "graphql_email"
  - "web"
paths:
  - ".sqlx/query-93c78ea025d39443fcf9618fafa4c734b23ef5854b64233a196d19241a4e0eb6.json"
  - "apps/web/src/features/block-email/util/emailHotkeys.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/lib/queries/access-requests/requests.test.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.test.ts"
  - "apps/web/src/lib/queries/email/graphql/mapper.test.ts"
  - "apps/web/src/lib/queries/email/graphql/optimistic-thread.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/done-projection.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/done-projection.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-view.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-view.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.test.tsx"
  - "apps/web/src/lib/urql-solid/infinite-query-observer.ts"
  - "crates/complete_graph/AGENTS.md"
  - "crates/complete_graph/src/edges.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/src/domain/models/thread.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/graphql_email/src/loaders/test.rs"
  - "crates/graphql_email/src/objects.rs"
  - "docs/agent-guide/email.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(email): stop Signal rows flickering and jumping after mark done

[#8165](https://github.com/macro-inc/macro/pull/8165), merged 2026-10-19.

## Symptom

Done emails could flicker back into Signal, jump to a different date group, or move the scroll position.

## Root cause

Shared email records carried a view-dependent sort timestamp that other readers could overwrite. Query authority changes and repeated hotkey mutations could expose inconsistent rows and trigger repeated refreshes.

## Fix

The GraphQL mappers derive ordering from underlying timestamps per mail view. Done projection, active-reader refresh, and the email and Soup hotkeys are adjusted to keep optimistic results stable and ignore repeated key events.

## How it was found

A user recording and cache-authority traces showed the jumps. Database checks showed conflicting sort timestamps and rapid archive bursts.

## Prevention

`queries/soup/graphql/active-queries.test.ts`, `done-projection.test.ts`, and `mail-view.test.ts` cover the updated refresh, optimistic projection, and view ordering. `service-storage/graphql-soup.test.ts` checks the GraphQL mapping.

## Prior art

- [#7655](https://github.com/macro-inc/macro/pull/7655): Addressed ordering for Signal mail with returned reminders.
