# graphql_ai_usage

## What it is

Backs the AI usage meter: the GraphQL inbound adapter for `aiUsageUpdates`,
which pushes the signed-in user their own AI usage position, as the
`GET /ai-billing/summary` body, whenever it changes.

## Start here

- `src/subscriptions.rs`: the subscription root and its request data.
- `crates/billing/ai_billing/core/src/realtime.rs`: who is woken by which change,
  recomputation, the period-reset timer.

## Scope

- Owns: the GraphQL shape of live AI usage.
- Not here: announcing changes and computing positions → `crates/billing/ai_billing`
  (and `crates/billing/ai_usage` for the channel); the web client →
  `apps/web/src/lib/service-clients/service-storage/graphql-ai-usage-updates.ts`.

## Boundaries

- Depends on: `ai_billing` (`AiUsageSubscriptionService`), `graphql_common`.
- Used by: `complete_graph` (merged subscription root); the document storage
  service inserts `AiUsageSubscriptions` into GraphQL request data.

## Checks

- `just rust-test -p graphql_ai_usage`.
- Changing the schema: regenerate `static_assets/schema.graphql`
  (`complete_graph` SDL test) and the web client's generated types.

## Gotchas

- The resolver takes no user argument: it subscribes only the authenticated
  caller, and a push is always that caller's own position.
- `snapshot` is the REST summary's JSON, snake_case, not GraphQL-cased: the
  web app writes it straight into the summary's TanStack cache entry.
