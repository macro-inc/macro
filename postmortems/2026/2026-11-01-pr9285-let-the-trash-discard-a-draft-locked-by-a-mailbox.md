---
pr: 9285
title: "fix(email-compose): let the trash discard a draft locked by a mailbox conflict"
date: 2026-11-01
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/compose-view-state.ts"
  - "apps/web/src/features/email-compose/primitives/draft-action-hotkeys.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/views/compose-layout.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-message/core/message-operation.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): let the trash discard a draft locked by a mailbox conflict

[#9285](https://github.com/macro-inc/macro/pull/9285), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

Clicking the trash icon in the new-email composer did nothing on a draft whose mailbox write needs a decision. The common case is an Outlook draft with an attachment that the server marks as conflicting with the mailbox copy. Delete in the thread's … menu still worked.

That state locks the composer, and the lock also covered discard. The trash button and Cmd+Shift+D were disabled, and the discard itself returned early, so nothing happened. The server already deletes such a draft: `delete_draft_message` refuses only while a worker holds the draft, once delivery has started, after an unknown send, or with an active send attempt.

## Fix

Editing stays locked. Discard gets its own gate:

```
operation                         editing   discard (before → after)
CONFLICT (draft conflict)         locked    locked → allowed
UNCERTAIN (creation/attachment)   locked    locked → allowed
UNCERTAIN (send unknown)          locked    locked
SUBMITTING / CONFIRMING           locked    locked
FAILED (send rejected)            locked    locked
CANCELLED (access revoked)        locked    locked
needs reload after "Use mailbox"  locked    locked
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`

## Prior art

_not recorded_
