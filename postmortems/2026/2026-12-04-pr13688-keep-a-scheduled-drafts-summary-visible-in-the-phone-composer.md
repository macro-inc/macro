---
pr: 13688
title: "fix(email): keep a scheduled draft's summary visible in the phone composer"
date: 2026-12-04
area: "email"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): keep a scheduled draft's summary visible in the phone composer

[#13688](https://github.com/macro-inc/macro/pull/13688), merged 2026-12-04.

## Symptom

On a phone, a scheduled new email whose time the user was changing showed
only "Cancel change" in its header: the summary saying when it is scheduled
and what the change will do had no width left. The email end-to-end browser
suite failed `states-send1-phone.spec.ts` on `main` from #13361 on.

## Root cause

#13361 put a Delete draft button first in the phone composer's header. The
header is one row, and the schedule summary is the part that shrinks
(`min-w-0`, truncated), so the extra button took its last 32 pixels once its
action read "Cancel change". A scheduled draft cannot be deleted anyway: the
composer only says to cancel the schedule first, and #13361 itself leaves
Discard draft out of a scheduled row.

## Fix

The new email's phone header leaves Delete draft out while the draft is
scheduled, as its row does, and the summary keeps the room it had before.
The Back sheet's Delete Draft still says to cancel the schedule first.

## How it was found

Failing test: the `Email end-to-end (browser)` workflow on `main`.

## Prevention

`states-send1-phone.spec.ts` ("the picker of a held message on a phone
shows its time, a proposal and a cancel under way") fails on this bug; it
runs on each push to `main` that changes the app or services, and daily.

## Prior art

- [#13361](https://github.com/macro-inc/macro/pull/13361) postmortems/2026/2026-12-03-pr13361-let-phones-discard-a-draft-from-the-open-draft.md: added the header's trash and left Discard draft out of scheduled rows, but kept the trash in a scheduled draft's header, where the summary needs the width.
- [#1972](https://github.com/macro-inc/macro/pull/1972) postmortems/2026/2026-03-16-pr1972-mobile-scheduled-send.md: the phone header is tight enough that the date selector went icon-only to fit; a control added there takes room from the schedule text.
