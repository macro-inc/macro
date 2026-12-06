---
pr: 7058
title: "fix(email): stop pinning one person's name onto every email from a shared sender"
date: 2026-09-26
area: "email"
crates:
  - "email_service"
  - "web"
paths:
  - "apps/web/src/features/entity/extractors/entity-email-participants.tsx"
  - "apps/web/src/features/entity/tests/entity-email-participants.test.tsx"
  - "services/email_service/src/util/sync_contacts.rs"
  - "services/email_service/src/util/sync_contacts/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop pinning one person's name onto every email from a shared sender

[#7058](https://github.com/macro-inc/macro/pull/7058), merged 2026-09-26.

## Symptom

Messages from a shared sender address could all display one person's name in the email list.

## Root cause

The participant extractor preferred an address-book-backed display name over each message's From name. Synced Other Contacts also bypassed normal shared-address name cleanup.

## Fix

Prefer `participant.name` in `entity-email-participants.tsx` and retain the display-name lookup as fallback. Run Other Contacts through `normalize_contact_name` in `services/email_service/src/util/sync_contacts.rs`.

## How it was found

_not recorded_

## Prevention

`entity-email-participants.test.tsx` covers per-message names and fallbacks. `sync_contacts/test.rs` covers name normalization for shared sender addresses.

## Prior art

None found.
