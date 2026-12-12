---
pr: 1145
title: "fix(mail): open Mail's list from the Back of the email Mail reopens"
date: 2026-12-12
area: "mail"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/tests/view-restoration.test.tsx"
  - "apps/web/src/components/app/split-layout/view-restoration.ts"
  - "apps/web/src/features/email-view/components/EmailDetailView.test.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/core/thread-back.test.ts"
  - "apps/web/src/features/email-view/core/thread-back.ts"
  - "apps/web/src/features/email-view/route-views.tsx"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-12-pr1145-open-mail-s-list-from-the-back-of-the-email-mail-reopens.md"
severity: user-facing
source: written
---

# fix(mail): open Mail's list from the Back of the email Mail reopens

[#1145](https://github.com/macro-inc/macro-internal/pull/1145).

## Symptom

With another view open (Notifications), the Mail icon in the app's left bar
reopened the email Mail was left on, full width. Its Back returned to that
other view instead of showing Mail's inbox list.

## Root cause

Resuming Mail opens its last entry as a fresh history entry after whatever the
split showed, so the thread's previous entry is the view the person came from.
`EmailDetailView`'s Back and Escape decided only from that previous entry
(`threadBackStepsThroughHistory`) and ignored `email.listOpenedThread`, which
Done, Trash and the step keys already read. A thread first opened somewhere
other than Mail's list carried no such mark at all, so after a resume it was
also left out of Mail's list for Done, Trash and the step keys.

## Fix

Back and Escape now leave the way every other exit does: to Mail's list for a
thread reached from Mail, back through history otherwise. `useViewRestoration`
takes a `resumeState` option that adjusts the entry state a resume restores,
without touching the history entry's own; Mail uses it to mark the thread it
resumes as opened from its list (`resumedMailEntryState`), so entering Mail
from the rail, <kbd>g</kbd> <kbd>e</kbd> or the phone dock treats that thread as
part of Mail's list.

## How it was found

A screen recording of the Notifications → Mail icon → Back flow.

## Prevention

`EmailDetailView.test.tsx` covers Back and Escape of a thread marked as opened
from Mail's list behind another view, `view-restoration.test.tsx` covers a
resume restoring the view's adjusted state while Back keeps the entry's own,
and `thread-back.test.ts` covers the mark; the first two fail without the
change. The existing Search tests now also press Back.

## Prior art

- #13521 and #13596 made a thread opened from Search step back on every exit
  and kept list-opened threads in Mail's list; Back alone kept reading only the
  previous entry.
- #8593 added view restoration, which resumes a view as a fresh entry: state
  that says how a view was reached must come with the resume.
- #318 limited what Agents may resume (`shouldCapture`); this adds the
  matching hook for what a resume restores.
- #12944 made a second rail press return an open item to its list; that path
  was already right.
- #7032 made Escape close a thread to the list it came from.
