---
description: "A new record is created under an id the client chose, shown from the cache before the server answers."
paths:
  - "apps/web/src/lib/queries/**"
  - "apps/web/src/features/**/queries/**"
  - "apps/web/src/lib/service-clients/service-storage/graphql/**"
  - "apps/web/src/features/passwords/graphql/**"
globs: "apps/web/src/lib/queries/**,apps/web/src/features/**/queries/**,apps/web/src/lib/service-clients/service-storage/graphql/**,apps/web/src/features/passwords/graphql/**"
alwaysApply: false
---

# Create records under a client-chosen id

A create that waits for the server to name its record shows nothing until the
answer, makes a second record when its request is sent twice, and needs an
overlay or a refetch to draw the row. One id, chosen by the client, removes all
three.

- **FE-81** A create is one GraphQL mutation sent with `executeOptimisticMutation`
  or `optimisticMutationContext` (`@graphql-cache/exchange/optimistic`):
  - Mint the record's id on the client (`uuid` v7) and send it in the input. The
    server creates under it, and answers a repeat with the record the first
    request made.
  - Pass the same id as `uuid`: it keys the queued mutation. A resend replaces
    one still waiting; one already out is sent too, and the server's answer to
    a repeat keeps a single record. The queue is stored, so the create
    survives a reload or being offline.
  - The optimistic response is the complete record, as the server will return
    it; the reply replaces it in place.
  - `updates` link the record into every cached list it belongs in
    (`prependUnique`, `upsertByField`, `upsertEmbeddedLink`). A list whose
    filter can't be judged locally is left to `revalidations`, limited to lists
    the cache doesn't maintain (FE-58).
  - Send later edits of the record through the same queue, so they follow the
    create. A refused create is rolled back by the cache; tell the user.
- Never draw a new row from a component store, a temporary id swapped for the
  server's, or TanStack `setQueryData`, and never refetch a maintained list
  after the create.
- Copy [the password folder create](../../../apps/web/src/features/passwords/queries/vault-metadata.ts)
  for a flat list and [`task-create.ts`](../../../apps/web/src/lib/queries/task-create.ts)
  for grouped Soup lists.
- Add the mutation to `creates` in
  [`mutation-coverage.test.ts`](../../../apps/web/src/lib/queries/mutation-coverage.test.ts)
  with its `clientId` path and no `gap`. The gaps there are older creates still
  to move; don't add one without the user's decision.

Check: `bunx vitest run src/lib/queries/mutation-coverage.test.ts` from
`apps/web`; the engine's interleavings are in
`crates/local_cache/cache_core/tests/optimistic_create_fuzz.rs`.
