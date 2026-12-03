# graphql_activity

## What it is

Backs the Activity feed feature across the app: a GraphQL adapter exposing
three read surfaces over the `activity_events` log — the viewer's feed, a
trailing-year overview, a per-entity `activity` edge (batched via
DataLoader) — plus database/form timelines and a realtime subscription.

## Start here

- `src/lib.rs`: read the crate doc — it lists exactly which resolver answers
  which surface and why entities carry only `entityType`/`entityId`
  references (clients resolve names from their Soup cache).
- `src/loaders.rs`: `EntityActivityLoader` — the batched per-entity edge;
  touch this when activity needs to appear on a new Soup entity type.
- `src/feed.rs` / `src/overview.rs`: the viewer feed and yearly aggregate.
  The feed's `scope` input picks the viewer's own activity (`MINE`) or their
  teammates' (`TEAM`). `TEAM` rows are filtered to entities shared with the
  viewer in storage (`activity`'s `teammate_feed`); its pages can come up
  short, or empty, with a cursor, and clients keep paging.
- `src/timeline.rs`: by-id, access-checked timelines for databases/forms; authorized keys share the entity activity DataLoader.
- `src/subscriptions.rs`: the realtime `activityUpdates` subscription.
- `src/objects.rs`: `GraphqlActivityEvent` exposes the signed invocation correlation and stored action tag for session activity consumers, plus the optional display verb.

## Scope

- Owns: GraphQL objects/resolvers over activity; not the event log itself →
  `crates/activity`.

## Boundaries

- Depends on: `activity` (realtime feature), `entity_access`, `graphql_common`.
- Used by: `complete_graph`.

## Recipes

- Add activity to a new Soup entity: `src/loaders.rs` (reader) →
  `crate::activity` port implementation for that entity → wire the edge on
  the entity's GraphQL object in `complete_graph`.

## Checks

- `cargo test -p graphql_activity`.

## Related

- Rules: `.agents/rules/rust/architecture.md`

- Realtime `activityUpdates` filters payloads first, then rechecks current access for project and CRM records on the retained record immediately before yielding it; use the activity domain visibility policy and terminate the stream on permission or payload lookup errors without awaiting the subscription forwarder.

- Entity activity DataLoader batches share one request-viewer `ActivityPayloadVisibility` check after deduplicating event IDs across aliases; restore each edge's order from the filtered rows. Realtime updates use the same policy before serialization. Unavailable authorization fails closed.
