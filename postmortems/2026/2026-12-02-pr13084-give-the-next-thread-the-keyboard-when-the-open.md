---
pr: 13084
title: "fix(mail): give the next thread the keyboard when the open one moves on"
date: 2026-12-02
area: "mail"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
severity: user-facing
source: backfilled
---

# fix(mail): give the next thread the keyboard when the open one moves on

[#13084](https://github.com/macro-inc/macro/pull/13084), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Beside Mail's reading pane, marking the open thread done from inside it (its Mark done button or E), stepping with j/k, or saving its own Remind me opens the next thread in place of the open one. The open thread's view held the keyboard and is replaced, so focus fell to the page and the arrows, E and Undo did nothing until a click. The thread's navigation (`use-email-detail-list-navigation.ts`) now asks the pane to focus the thread it opens, through the same `requestFocus` that opening a row from the list uses. It asks only when the pane accepted the thread and the reader still had the keyboard (or nothing else had it), so a step that waits, like Send and mark done or a page still loading, never pulls the keyboard back from somewhere the person moved to. Full-width threads are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts`

## Prior art

_not recorded_
