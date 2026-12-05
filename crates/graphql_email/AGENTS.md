# graphql_email

GraphQL inbound adapter for Email: message object types, the `EmailThread` edge
resolvers, viewer email settings, idempotent send/cancel/status (`src/send.rs`)
and draft and thread mutations. Sync, sending and storage are `crates/email`
(through its ports); thread membership in Soup is `crates/graphql_soup`.

## Checks

- `cargo test -p graphql_email` (`SQLX_OFFLINE` unset).

## Gotchas

- Project stored `detected_language` as nullable `detectedLanguage`; do not detect
  language in resolvers.
- The content loader's cost cap is per batch (`EmailContentLimits`): one
  operation gets 20 threads and 100 messages, a streamed sync page 500 and
  10,000.
- The metadata and Mail projection loaders are `HashMapCache` loaders with the
  cache off (`DataLoader::new` would have no cache at all). Only query-only
  requests turn it on, so `graphql_soup` can prefetch a page's threads in one
  batch: subscription data outlives a payload, and a mutation request may read
  a thread before and after changing it.
- Build one `EmailServiceEmailContentReader` per request and clone it into the
  metadata, Mail projection and content loaders: its access loader
  (`src/loaders/thread_access.rs`) merges their threads into one
  `generate_email_thread_view_access_receipts` call. Its dispatch threshold
  (`THREAD_ACCESS_DISPATCH_KEYS`) stays above the largest Soup page
  (`PAGE_THREADS`); raise them together. It keeps no answers, and its span
  records the opaque `viewer_id`, never the email-bearing user id.
- A dropped request (closed tab, lost connection) drops its resolver partway,
  so a write can be cancelled before it commits, or stop between committing
  locally and handing off to the provider. `markEmailThreadSeen`,
  `markEmailThreadUnread`, `setEmailThreadState`, `setEmailThreadArchived`,
  `setEmailThreadsArchived`, `updateEmailThreadLabel`,
  `setEmailThreadFolderStates`, `deleteEmailDraft`, `sendEmailAttempt` and
  `cancelEmailSend` run their writes through `run_on_own_task` in
  `src/mutation.rs`, which finishes them anyway. `saveEmailDraft`,
  `sendEmailMessage` and `resolveEmailMessageOperation` still run inline.
  Resolver tests prove a write outlives its request with the `WriteGate` in
  `src/test_support.rs`.
- Spam and Trash writes (`src/mutation/folders.rs`) are bounded, with
  per-thread acknowledgements and a nullable primary-backed Mail row.
- `GraphqlEmailProvider` includes IMAP; credentials never enter GraphQL. A send
  refusal exposes its phase, class and recipient position, never an address.
