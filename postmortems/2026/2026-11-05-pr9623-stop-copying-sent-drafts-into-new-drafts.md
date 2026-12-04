---
pr: 9623
title: "fix(email-compose): stop copying sent drafts into new drafts"
date: 2026-11-05
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-drafts.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): stop copying sent drafts into new drafts

[#9623](https://github.com/macro-inc/macro/pull/9623), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Emails that were already sent kept reappearing as drafts. Opening the
thread showed a duplicate draft holding the sent reply.

Telemetry showed the sequence. A reply's send reached `SENT`, and less
than half a second later the same browser tab minted a new reply-draft
handle on the same thread, replying to the same message. That draft was
then saved to the server, although the user had already left the
thread. The affected session kept many tabs open, and its GraphQL
mutation queue held queued items for hours. Draft autosaves ride that
queue, while sends go through the separate email journal, so sends
completed while draft saves were still settling.

## Fix

When a draft is sent or scheduled elsewhere, any other composer still
holding it keeps text the server never received as a new draft
(`detachFromObsoleteDraft`). It decided that by comparing its edit
counter to `persistedEditVersion`, which advanced only when a save
committed before the save call returned. A queued save commits later
and never advanced it, so every queued edit looked unsaved:

```
before                                  after
------                                  -----
edit -> save returns 'queued'           edit -> local write (revision r, edit e)
queue commits later                     queue commits; identity read reports
  (persistedEditVersion stays 0)          acknowledgedRevision >= r
draft sent from another tab             persistedEditVersion = e
composer sees 'sent', 0 < editVersion   draft sent from another tab
  -> sent text saved as a new draft     composer sees 'sent', nothing unsaved
                                          -> composer clears, no new draft
```

Separately, thread views keep a reply draft that drops out of a later
snapshot, so a composer survives replica lag. A sent draft drops out the
same way, so other open views kept offering the sent reply as an
editable draft.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`
- `apps/web/src/features/email-thread/primitives/email-thread-state.test.ts`

## Prior art

_not recorded_
