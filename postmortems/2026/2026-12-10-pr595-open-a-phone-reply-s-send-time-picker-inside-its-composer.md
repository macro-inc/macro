---
pr: 595
title: "fix(email-compose): open a phone reply's send-time picker inside its composer"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/date-selector.tsx"
  - "apps/web/src/features/email-compose/components/email-date-selector.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/tests/email-e2e/states-send1-phone.spec.ts"
severity: user-facing
source: written
---

# fix(email-compose): open a phone reply's send-time picker inside its composer

[#595](https://github.com/macro-inc/macro-internal/pull/595).

## Symptom

On a phone, a screen reader could not reach the send-time options of a reply. The clock opened its menu, but the options were hidden from assistive technology. A browser test could only find them by CSS, not by role.

## Root cause

The phone reply composer is a fullscreen modal dialog, and a modal dialog hides the rest of the page from assistive technology. The send-time picker (`DateSelector`) always mounted its menu on the page body, outside the dialog. The same composer's recipient and sender pickers already mount inside the dialog's `.portal-scope`, but the date selector had no way to do so.

## Fix

`DateSelector` and `EmailDateSelector` take `portalScope: 'local'`, which mounts the menu in the closest `.portal-scope`, as `ChipCombobox` and `Dropdown` do. The phone reply passes the same scope as its envelope (`composePortalScope`). Desktop and the new-message composer, which are not in a dialog, still mount on the body.

## How it was found

A dev walk of the phone reply composer for another fix. Its script had to find the picker's options by CSS, because by role they were hidden.

## Prevention

`states-send1-phone.spec.ts` opens a phone reply's clock and picks Tomorrow by role inside the reply composer. It fails while the menu mounts outside the dialog.

## Prior art

- macro-inc/macro#3634 (`2026-05-28-pr3634-dropdown-scope-and-dismiss-fix.md`): the phone share drawer's dropdown portaled to the body. A phone sheet's pickers mount in its portal scope.
- macro-inc/macro#5026 (`2026-07-20-pr5026-recipient-selector-focus-issue.md`): the compose recipient fields got the compose portal scope; this brings the send-time picker in line with them.
- macro-inc/macro#2741 (`2026-04-21-pr2741-fix-busted-portal-scoping-in-email-base-input.md`): a wrong scope value breaks a picker as badly as a missing one. The phone reply uses `local`, like its envelope.
- macro-inc/macro#728 (`2025-12-19-pr728-re-add-portal-scoping-for-in-modal-popovers.md`): a modal's content carries `portal-scope`, and each child picker opts in by context.
