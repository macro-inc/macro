---
pr: 625
title: "fix(crm): keep keyboard focus on a record's archive after a refused save"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/record-visibility-action.tsx"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr625-keep-keyboard-focus-on-a-record-s-archive-after-a-refused-save.md"
severity: user-facing
source: written
---

# fix(crm): keep keyboard focus on a record's archive after a refused save

[#625](https://github.com/macro-inc/macro-internal/pull/625).

## Symptom

On a company or person page, when the server refused an Archive or Restore confirmed from its dialog, the dialog stayed open with its error, but keyboard focus had left it. Enter did nothing, and Tab started again from the top of the page, so trying again needed the mouse.

## Root cause

While the save is pending the dialog's confirm button is disabled, and a disabled button loses focus. On desktop focus fell to the page; on phones the confirmation sheet focused itself about 50 ms later. The failure path put focus back only on the record's own Archive or Restore button, and only when the confirmation was closed, so with the dialog open nothing was refocused. It also ran inside the failure callback, which for a company archive can come before the change stops pending, while the button is still disabled.

## Fix

Focus is restored once the change stops pending, to the button that was pressed: the dialog's confirm while it is open, otherwise the record's button. This happens only when nothing else holds focus, or when the sheet that holds that button took focus itself. That matches the record's cleanup path, and the list's confirmation (#622) does the same.

## How it was found

Found while fixing the list's Archive (#622), whose confirmation had the same drop and now refocuses its pressed button after a failed save. A focus-event probe in the functional fixture showed the phone sheet taking focus about 50 ms after the confirm was disabled.

## Prevention

The functional `crm-record-unavailable` spec confirms Archive with the keyboard on desktop and phone for a company and a person, has the server refuse, and expects focus on the confirm. It then retries with Enter and expects focus on Restore. On phone it waits for the sheet to take focus before refusing, as a real server answer would. Without the fix the desktop cases fail on main, and the phone cases fail without the sheet rule.

## Prior art

- #609 (fix(crm): keep keyboard focus in the company picker while it saves): the same cause, a control disabled during a CRM save drops focus. There the control stayed focusable while saving; here the shared confirmation still disables its button, so focus is put back after the failure.
- #13735 (return focus after the stage confirmations): the shared `ConfirmDialog` returns focus only to a trigger, so callers supply their own target. This record does that for success, cancel, and now failure.
- #13703 (fix(crm): keep focus on the record after Archive or Restore) and #9572: the success and cleanup paths this change follows, including the rule that a sheet focusing itself isn't someone moving on.
- #622: the same refocus after a failed save for the list's confirmation.
