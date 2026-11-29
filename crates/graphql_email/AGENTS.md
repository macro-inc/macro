# graphql_email

## What it is

Backs the Email feature: the GraphQL inbound adapter exposing message object
types, the `EmailThread` edge resolvers, and draft mutations.

## Start here

- `src/objects.rs`: `GraphqlSoupEmailMessage`, `GraphqlMailPreviewMessage`, and
  the loaders that fetch message bodies vs. previews.
- `src/send.rs`: idempotent send/cancel/status plus actor/inbox-scoped pending-send pagination.
- `src/mutation.rs`: `GraphqlEmailMutation` (save/delete draft, mark seen/unread,
  update label).
- `src/loaders.rs`: DataLoader batching for thread metadata, mail projection,
  and content, keyed by thread/message id. `src/loaders/thread_access.rs`:
  the View check the three readers of one request share.
- `src/user_query.rs` / `src/user_objects.rs`: viewer-scoped email settings
  (labels, links, sync status) separate from message content.

## Scope

- Owns: GraphQL types and resolvers for email messages, threads, drafts, and
  viewer email settings.
- Not here: email sync, sending, and storage — `crates/email`; thread
  membership in Soup → `crates/graphql_soup`.

## Boundaries

- Depends on: `email` (ports only), `email_utils`, `entity_access`,
  `graphql_common`.
- Used by: `complete_graph` (schema composition), `graphql_soup` (email edge).

## Recipes

- Add a field to a message/thread type: `src/objects.rs` → its loader in
  `src/loaders.rs` if the field needs a new fetch.
- Add a draft mutation: `src/mutation.rs` → `EmailMutationService` port (in
  `email`) → the service implementation that backs it.

## Checks

- `cargo test -p graphql_email` (`SQLX_OFFLINE` unset).

## Gotchas

- Build one `EmailServiceEmailContentReader` per request and clone it into the
  metadata, Mail projection and content loaders: its access loader merges the
  threads they ask for at the same time into one
  `generate_email_thread_view_access_receipts` call. Its dispatch threshold
  (`THREAD_ACCESS_DISPATCH_KEYS`) stays above the largest Soup page
  (`PAGE_THREADS`, the metadata and Mail projection loaders' batch size), so
  a full page's readers share one check; raise them together. It keeps no
  answers (subscription data outlives a payload) and its span records the
  opaque `viewer_id`, never the email-bearing user id.

## Related

- Rules: `.agents/rules/rust/architecture.md`
