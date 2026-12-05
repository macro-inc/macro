---
pr: 13092
title: "fix(mail): give a full-width thread the keyboard when Undo reopens it"
date: 2026-12-02
area: "mail"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/components/EmailReader.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/reader-pane.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
severity: user-facing
source: enriched
---

# fix(mail): give a full-width thread the keyboard when Undo reopens it

[#13092](https://github.com/macro-inc/macro/pull/13092), merged 2026-12-02.

## Symptom

Undoing Marked as done from a toast reopened a full-width email thread, but its keyboard shortcuts stayed inactive until a click.

## Root cause

The toast button retained focus, and the old take-focus request lived in the reading pane that full-width email does not mount.

## Fix

The Email view context holds a `takeKeyboard` request tied to the thread navigation. `EmailDetailView.tsx` takes focus when it mounts for that ID and consumes the request.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/email-view-context.test.tsx` and `use-email-detail-list-navigation.test.ts` cover focus requests, Undo, and navigation.

## Prior art

None found.
