---
pr: 8792
title: "fix(email-compose): keep draft identity after a From switch or reload"
date: 2026-10-29
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/compose-host-adapter.ts"
  - "apps/web/src/features/email-compose/compose-route-draft.test.tsx"
  - "apps/web/src/features/email-compose/compose-route-draft.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/email-compose.tsx"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-transfer.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/tests/composer.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): keep draft identity after a From switch or reload

[#8792](https://github.com/macro-inc/macro/pull/8792), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

A From switch on a saved draft moves it to a new draft and thread in the destination inbox. The composer kept the old draft's local revision, so the next save on the device failed with "This draft changed while saving". A draft opened from Drafts stayed on its old thread, which the cache refresh had already removed, so the pane showed the not-found page. A new compose also never put its draft in the URL, so a reload opened an empty composer.

## Fix

After the server commits a move, the composer resets its local revision, drops the old draft's local copy, and takes the new draft id. It starts the save with the new From before the host navigates. A thread pane then opens the new thread. A compose pane stays open. A reply stays on its conversation, as before.

The compose route keeps its draft in its `email-compose.draft` URL param, replacing the current history entry, and opens from it after a reload. A draft the composer opened from the route stays there right away, even while its save is still queued, so further reloads reopen it. A created or moved draft is recorded only once the server confirms it. The param defaults to empty, so older URLs and saved layouts still open.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/compose-route-draft.test.tsx`
- `apps/web/src/features/email-compose/primitives/draft-transfer-identity.test.ts`
- `apps/web/src/features/email-compose/tests/composer.ts`

## Prior art

_not recorded_
