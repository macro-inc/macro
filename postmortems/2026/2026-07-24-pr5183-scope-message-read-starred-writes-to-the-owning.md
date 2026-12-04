---
pr: 5183
title: "fix(email): scope message read/starred writes to the owning inbox"
date: 2026-07-24
area: "email"
crates:
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-0df754458a7a7e50fd7cdc9a66f170bd25959079efaf0bb0c916acae2234f90d.json"
  - ".sqlx/query-714f0e8d34476dcc43f7ee64ea1a429f9420fe1403f56b6c472640efd43451ce.json"
  - ".sqlx/query-b4dee63c4a43a3451a781ef80fcc67300c2f673a0f7a7f6497690bb3adc8f06c.json"
  - ".sqlx/query-b953e348e90811fb7c465644244fbbe6e85359ff6537ee78f3cd995c4f2d0d5d.json"
  - ".sqlx/query-e2100096a00a83acde37202e2bf4671f9cb011e78f79828f204b770f56202164.json"
  - ".sqlx/query-ff775ebda62e79f83385d44e4cf96680f8a5d43da78cd53fbd0b19eb56bb10ce.json"
  - "crates/email_db_client/fixtures/message_read_status.sql"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_db_client/src/messages/update.rs"
  - "services/email_service/src/api/email/messages/labels.rs"
  - "services/email_service/src/api/email/threads/seen.rs"
  - "services/email_service/src/pubsub/gmail_ops/operations/modify_message_labels.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/update_labels.rs"
severity: user-facing
source: backfilled
---

# fix(email): scope message read/starred writes to the owning inbox

[#5183](https://github.com/macro-inc/macro/pull/5183), merged 2026-07-24.

## Symptom

Threads opened in Macro sometimes stayed unread, or reverted to unread shortly after being opened.

`update_message_read_status_batch` and `update_message_starred_status_batch` joined `email_links` and filtered on `l.fusionauth_user_id`, and two of their three callers passed the **calling user's** fusion id rather than the link's:

- `api/email/threads/seen.rs` (read)
- `api/email/messages/labels.rs` (read *and* starred)

An inbox is not always owned by the macro user acting on it:

- Shared mailboxes are promoted to their own macro user with a freshly minted fusion id (`macro_db_client::shared_inbox::promote_link_to_shared`), and the link is re-homed onto it.
- Delegated inboxes are reached through `macro_user_links` edges, where the link belongs to a different macro/fusion user entirely.

For those inboxes the caller's fusion id never matches the link's, so the update matched **zero rows** — logged as a `warn` while the surrounding transaction committed successfully.

## Root cause

_not recorded_

## Fix

- **Scope all three helpers in `messages/update.rs` by `link_id`** and drop the `email_links` join. This removes the caller-identity parameter entirely, so the wrong value can no longer be passed. Inbox-sync already called these with the link's own `fusionauth_user_id`, so those sites are behaviour-preserving.
- **Fail loudly rather than warn** when a non-empty id list matches no rows in the read batch. That state means the ids and the link disagree, which is a scoping bug rather than a race — silently absorbing it is what hid this.
- **`/seen` now writes the thread flag unconditionally** inside the transaction, so a thread whose labels were already stripped can self-heal instead of being stuck. The event publish and Gmail sync stay gated on a message actually changing state.
- **Fixed the same caller-scoped bug in the message labels handler**, which affected both the read and starred paths.

## How it was found

_not recorded_

## Prevention

New coverage in `crates/email_db_client/src/messages/test.rs` with a dedicated fixture whose second link deliberately carries a `fusionauth_user_id` that differs from its `macro_id`, mirroring a shared inbox:

- marks messages read and returns the updated count
- **regression:** ids belonging to a different link than the one supplied are not updated, and the mismatch errors instead of being absorbed
- messages in other inboxes are left untouched
- the single-message helper returns `None` for a wrong link

`cargo test -p email_db_client` (203 passed) and `cargo test -p email_service` both pass; `cargo clippy` reports no new findings.

## Prior art

_not recorded_
