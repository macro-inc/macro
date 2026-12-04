---
pr: 9928
title: "fix(email-compose): judge a sent draft by the copy its send carried"
date: 2026-11-06
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle-source.test.tsx"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle.ts"
  - "apps/web/src/lib/queries/email/email-send-journal.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): judge a sent draft by the copy its send carried

[#9928](https://github.com/macro-inc/macro/pull/9928), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

Follow-up to #9623. That fix counted a queued save once the server acknowledged it, but "the server acknowledged it" only stands in for "it is in the sent email", and it fails in both directions:

- **Duplicate:** a send from this browser always carries the newest working copy. Another tab's composer could still hold edits whose own save had failed, or had been refused by the send's lock. It treated them as unsaved and copied the sent text into a new draft.
- **Duplicate after a restore:** restoring a draft (undo, cancelled send) kept the edit count of the text it replaced. When that draft was later sent elsewhere, it was copied into a new draft.
- **Lost text:** a composer that opened a draft before it had a working copy wrote its first edit without a revision to check. It overwrote what another tab had written, and its server save followed.

## Fix

```
tab A sends   capture working copy (generation G, revision R), lock it
              -> journal intent { workingCopy: G, R } -> server SENT
              -> remove intent; same transaction records sent-copy[id] = { G, R }

tab B sees    lifecycle read: server says sent
the draft     -> readSentWorkingCopy(id): live intent first, then the record
sent          -> persistence.unsavedEdits(editVersion, { G, R })
                   edits B wrote to G at revision <= R    delivered, composer clears
                   edits after them (refused by the lock) kept as a new draft
              no record (sent from another device): only acknowledged edits count
```

The send lock means no write lands after the capture. So every edit a composer managed to write to that generation is in the sent email, and that holds no matter when its own save would have settled.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-identity.test.ts`
- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`
- `apps/web/src/features/email-compose/queries/draft-lifecycle-source.test.tsx`
- `apps/web/src/lib/queries/email/local-draft-store.test.ts`
- `apps/web/src/lib/queries/email/local-drafts.test.ts`

## Prior art

_not recorded_
