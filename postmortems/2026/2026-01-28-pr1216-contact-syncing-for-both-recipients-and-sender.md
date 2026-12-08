---
pr: 1216
title: "fix(contacts): contact syncing for both recipients and sender + frontend invalidations through cgw"
date: 2026-01-28
area: "contacts"
crates: []
paths:
  - "infra/stacks/contacts-service/index.ts"
  - "js/app/packages/core/user/contactService.ts"
  - "js/app/packages/core/util/channels.ts"
  - "js/app/packages/macro-entity/src/components/Provider.tsx"
  - "js/app/packages/queries/contacts/contacts.ts"
  - "js/app/packages/queries/contacts/keys.ts"
  - "js/app/packages/queries/sync/SyncProvider.tsx"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/connection_gateway/src/client/email.rs"
  - "rust/cloud-storage/contacts_service/Cargo.toml"
  - "rust/cloud-storage/contacts_service/examples/worker.rs"
  - "rust/cloud-storage/contacts_service/src/config.rs"
  - "rust/cloud-storage/contacts_service/src/main.rs"
  - "rust/cloud-storage/contacts_service/src/queue.rs"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
severity: user-facing
source: enriched
---

# fix(contacts): contact syncing for both recipients and sender + frontend invalidations through cgw

[#1216](https://github.com/macro-inc/macro/pull/1216), merged 2026-01-28.

## Symptom

Contacts synced after sending a channel message or email. Receiving one did not sync the sender into the recipient's contacts.

## Root cause

Contact syncing was triggered only for the sender, and the frontend contact resource did not subscribe to gateway invalidation events.

## Fix

Expand contact syncing to recipients as well as senders. Add `invalidate_contacts` to the connection gateway client and handle `contacts_invalidation` in `SyncProvider.tsx`. Move the frontend contact resource to an invalidatable query in `queries/contacts/contacts.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
