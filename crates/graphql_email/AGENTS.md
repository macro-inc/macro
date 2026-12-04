# graphql_email

## What it is

Backs the Email feature: the GraphQL inbound adapter exposing message object
types, the `EmailThread` edge resolvers, and draft mutations.

## Start here

- `src/objects.rs`: `GraphqlSoupEmailMessage`, `GraphqlMailPreviewMessage`, and
  the loaders that fetch message bodies vs. previews.
- `src/send.rs`: idempotent send/cancel/status plus actor/inbox-scoped pending-send pagination.
- `src/mutation.rs`: `GraphqlEmailMutation` (save/delete draft, send, mark
  seen/unread, thread state, Done/archive, update label, resolve a write
  conflict).
- `src/mutation/folders.rs`: bounded Spam and Trash writes with per-thread
  acknowledgements and a nullable primary-backed Mail row.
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

- The content loader's cost cap is per batch (`EmailContentLimits`): one
  operation gets 20 threads and 100 messages, a streamed sync page 200 and
  4,000. Its message pages go to the email service as one batch per
  hydration (`get_message_pages_parsed`/`_full`), never one call per thread:
  a page of threads read one by one held every primary-pool connection.
- The metadata and Mail projection loaders are `HashMapCache` loaders with the
  cache off (`DataLoader::new` would have no cache at all). Only query-only
  requests turn it on, so `graphql_soup` can prefetch a page's threads in one
  batch: subscription data outlives a payload, and a mutation request may read
  a thread before and after changing it.
- Build one `EmailServiceEmailContentReader` per request and clone it into the
  metadata, Mail projection and content loaders: its access loader merges the
  threads they ask for at the same time into one
  `generate_email_thread_view_access_receipts` call. Its dispatch threshold
  (`THREAD_ACCESS_DISPATCH_KEYS`) stays above the largest Soup page
  (`PAGE_THREADS`, the metadata and Mail projection loaders' batch size), so
  a full page's readers share one check; raise them together. It keeps no
  answers (subscription data outlives a payload) and its span records the
  opaque `viewer_id`, never the email-bearing user id.

- A dropped request (closed tab, lost connection) drops its resolver
  partway, so a write can be cancelled before it commits, or stop between
  committing locally and handing off to the provider.
  `markEmailThreadSeen`, `markEmailThreadUnread`, `setEmailThreadState`,
  `setEmailThreadArchived`, `setEmailThreadsArchived`,
  `updateEmailThreadLabel`, `setEmailThreadFolderStates`,
  `deleteEmailDraft`, `sendEmailAttempt` and `cancelEmailSend` run their
  writes through `run_on_own_task` in `src/mutation.rs`, which finishes them
  anyway. `saveEmailDraft`, `sendEmailMessage` and
  `resolveEmailMessageOperation` still run inline in the request. Resolver
  tests prove a write outlives its request with the `WriteGate` in
  `src/test_support.rs`.

## Related

- Rules: `.agents/rules/rust/architecture.md`
