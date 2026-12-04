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
source: backfilled
---

# fix(email): stop pinning one person's name onto every email from a shared sender

[#7058](https://github.com/macro-inc/macro/pull/7058), merged 2026-09-26.

## Symptom

In dev, every email from Cal.com shows **Nathan Flurry** as the sender in the mail list, even though the messages are organizer confirmations sent as `Cal.com <user@example.com>`.

Root cause (two layers):

1. **Display.** The mail-list participant label (`EntityEmailParticipants`) resolved a sender by first asking the display-name service for `macro|<address>` and only then looking at the participant's own name. `get_user_names_with_email` falls back to the viewer's `email_contacts.name` for that address, so a shared address resolves to one contact name for *every* message, overriding the per-message From name the server already provides (`COALESCE(from_name, contact.name)`). The thread view already labels senders by From name; the list was the odd one out.
2. **Data.** `email_contacts.name` for `user@example.com` was `Nathan Flurry`. Message ingest already drops From names for shared/automated addresses (`normalize_contact_name` / `is_generic_email`), but the Google People sync had no such guard: Google auto-harvests "other contacts" from the same headers (here the attendee confirmation `Nathan Flurry <user@example.com>` from Teo's booking with Nathan), and `upsert_sync` deliberately overwrites names with contact names.

## Root cause

_not recorded_

## Fix

- `apps/web` — `resolveParticipantName` now prefers the participant's per-message From name; the Macro/address-book lookup is the fallback for senders with no From name. New vitest reproduces the bug against the old ordering (`Received: "Nathan Flurry"`) and passes with the fix.
- `services/email_service` — names of Google **other contacts** go through `normalize_contact_name` before upsert, so shared/automated addresses never acquire a person's name from auto-harvested contacts. Saved (primary) contacts are user-curated and untouched. Unit tests added.

## How it was found

_not recorded_

## Prevention

- `bunx vitest run src/features/entity/tests/entity-email-participants.test.tsx` — 5 passed (2 fail on the old code with the exact reported symptom).
- `cargo test -p email_service --lib sync_contacts` — 9 passed (4 new).
- `just check` OK; `bun run check` (tsc) OK.
- Local stack (`.cursor/stack.sh`) with seeded Cal.com threads for a test user whose address book maps `user@example.com` → "Nathan Flurry":

Before:

[Mail list before: all four Cal.com rows show Nathan Flurry](https://cursor.com/agents/bc-e0ed823d-8616-4a6a-ba55-285c6e266310/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcalcom-sender-before.png)

After (organizer confirmations show `Cal.com`; the one attendee confirmation actually sent as `Nathan Flurry <user@example.com>` still shows Nathan):

[Mail list after: rows show Cal.com, and Nathan Flurry only for his own booking](https://cursor.com/agents/bc-e0ed823d-8616-4a6a-ba55-285c6e266310/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcalcom-sender-after.png)

## Prior art

_not recorded_
