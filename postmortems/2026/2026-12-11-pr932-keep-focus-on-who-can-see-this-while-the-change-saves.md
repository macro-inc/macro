---
pr: 932
title: "fix(crm): keep focus on who can see this while the change saves"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/record-privacy-menu.tsx"
  - "apps/web/tests/functional/crm-record-privacy.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
severity: user-facing
source: written
---

# fix(crm): keep focus on who can see this while the change saves

[#932](https://github.com/macro-inc/macro-internal/pull/932).

## Symptom

Choosing Team or Just me in a record's "Who can see this" menu with the keyboard left focus on the page instead of the control, so the next Tab started from the top.

## Root cause

The menu's trigger took the shared Button's `loading` and `disabled` while the change saved, which made it a native disabled button with `tabIndex` -1. If the trigger already held focus when the save started, Chromium blurred it the moment it became disabled; if the menu returned focus after that, `focus()` on a disabled button did nothing. Either way focus fell to the page, and nothing gave it back when the save ended. In tests the change answered before the menu finished closing, so focus landed on an enabled trigger.

## Fix

While the change saves, the trigger stays focusable with `aria-busy`, `aria-disabled` and `data-disabled` (which the Button styles as disabled), shows the spinner in place of its icon, and ignores opening until the change answers.

## How it was found

A dev walk of the private records rollout: with a real network round trip, focus fell to the page after every keyboard or mouse choice.

## Prevention

The record privacy spec holds the change unanswered, checks the control is busy and keeps focus, that Enter does not reopen the menu while it saves, and that focus stays after the answer. It fails without the change, on focus while the change saves.

## Prior art

- [#588](https://github.com/macro-inc/macro-internal/pull/588) and [#597](https://github.com/macro-inc/macro-internal/pull/597): the same browser behavior on CRM save buttons, fixed with `aria-disabled` and `data-disabled` and a re-entry guard; this applies it to a menu trigger.
- [#623](https://github.com/macro-inc/macro-internal/pull/623): returning focus to a menu trigger on close, which only works if the trigger can still take focus.
