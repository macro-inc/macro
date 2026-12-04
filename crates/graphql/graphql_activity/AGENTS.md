# graphql_activity

GraphQL reads over `crates/search/activity`'s log: the viewer's feed, a trailing-year
overview, a DataLoader-batched per-entity `activity` edge, database/form
timelines and the `activityUpdates` subscription. The `src/lib.rs` doc maps
resolvers to surfaces.

## Gotchas

- Activity carries only `entityType`/`entityId`; clients resolve names from
  their Soup cache. Activity on a new Soup entity type starts in
  `src/loaders.rs`, then the edge on that entity's object in `complete_graph`.
- The feed's `TEAM` scope is filtered in storage (`activity`'s
  `teammate_feed`), so its pages can come up short, or empty, with a cursor;
  clients keep paging.
- Database and form timelines are by id and access-checked, not
  loader-batched (they are not Soup items).
- `activityUpdates` rechecks current access for project and CRM records just
  before yielding a queued event, through the activity domain's visibility
  policy, and fails closed on permission lookup errors.
