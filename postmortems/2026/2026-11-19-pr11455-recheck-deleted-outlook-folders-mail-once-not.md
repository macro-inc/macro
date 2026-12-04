---
pr: 11455
title: "fix(email): recheck deleted Outlook folders' mail once, not every round"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_api_client"
  - "outlook_emulator"
paths:
  - ".sqlx/query-5625d5181864fedd9a5f1584f7a826d800085f451371bb4cc8cde529c3397c55.json"
  - ".sqlx/query-62eaf84e86ac60bdf3ad19efcc4f3a0a95194f7301342d4a76f623d933ed3bee.json"
  - ".sqlx/query-6f8cf44e825a9d63b59ca194d9273877528b65f8b64e9384893a2597a511e70e.json"
  - ".sqlx/query-faf7fd6f14ccfd44bc84057954a6605b148593bc47e3ba56239fa083d8c23ca5.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/test/outlook_import.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
  - "crates/email_api_client/src/outbound/outlook/transport/test.rs"
  - "crates/outlook_emulator/AGENTS.md"
  - "crates/outlook_emulator/src/control.rs"
  - "crates/outlook_emulator/src/lib.rs"
  - "crates/outlook_emulator/src/mailbox.rs"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: backfilled
---

# fix(email): recheck deleted Outlook folders' mail once, not every round

[#11455](https://github.com/macro-inc/macro/pull/11455), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Outlook message reads that Graph refuses with 403 are abandoned after three tries. Most of the abandoned reads in production came from one loop, not from distinct messages:

- Folder discovery runs about every five minutes. It queued a live recheck of every stored message whose folder had **ever** been deleted, on every run (`f.deleted_at IS NOT NULL` in `commit_catalog_lease`).
- A message Graph answers 404 for was read three times and settled as gone again on every round.
- A message Graph refuses with 403 was abandoned, then revived by the next round's enqueue (`available_at = now()`), so it was read three times and abandoned every 15 minutes, forever.

Every 403 seen in production is the first request of a live read (`GET /me/messages/{id}`) that follows a change; imports, which read every message of every folder, never got one. So this is not protected mail or folders outside the grant: Graph refuses these messages once a change takes them out of their folder. Where the loop above produced them, the message was already stored, and its stored copy stays as it was: mail the user deleted for good is still shown.

Graph's error code for those 403s was not recorded: reads kept only their status, and only writes logged the code. So it is still unknown whether these messages sit in Recoverable Items.

## Fix

```
discovery N   folder F missing from Graph's listing
              UPDATE ... SET deleted_at = now() RETURNING provider_id   -> [F]
              recheck stored mail of [F] + folders that moved in/out of Deleted Items
discovery N+1 F already deleted: RETURNING gives nothing, no recheck
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
