---
pr: 616
title: "fix(crm): give the no-access record page a way back and return focus to Share"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/components/access-denied.tsx"
  - "apps/web/src/features/crm/share-record-adapter.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/record-access-fallback.tsx"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr616-give-the-no-access-record-page-a-way-back-and-return-focus-to-share.md"
severity: user-facing
source: written
---

# fix(crm): give the no-access record page a way back and return focus to Share

[#616](https://github.com/macro-inc/macro-internal/pull/616).

## Symptom

On desktop, a member without CRM access who opened a company or person from a
shared pipeline got "You don't have access to CRM" with no Back or Close
control. Escape did nothing, and focus was on the page body. Phones show Go
back in their header. Separately, cancelling a company's or person's Share
dialog left keyboard focus on the page body instead of the Share button, unlike
documents.

## Root cause

On desktop, the record opens inside the Customers workspace, which hides the
list while a record is open. When access is denied, the workspace replaced
`CrmRecordDetail` (which owns the record's Back and focuses its pane on mount)
with the bare `CrmAccessDenied` empty state. The header next to it shows Back
only in stacked touch layouts, and no Escape handler was registered.

`ShareCrmRecord` opened its dialog from a plain `createSignal`. The desktop
Share dialog is a Kobalte dialog with no `Dialog.Trigger`, so nothing returned
focus on close. Documents open Share through `openDialog`, whose focus lock
(`useFocusLock`) records the opener and focuses it again when the dialog closes.

## Fix

`CrmAccessDenied` takes an optional back action. It renders a ghost **Back to
view** button, as the record's error state does, and focuses it on mount when
its split is the active one. On desktop the workspace's record fallback is the
new `CrmRecordAccessFallback`. It passes `view.host.record.close`, which returns
to the list the record was opened from, and registers Escape on the split's
hotkey scope only while the denial shows, so the split's other Escape actions
stay reachable the rest of the time. Touch keeps its header Go back.
`ShareCrmRecord` now opens through `createControlledOpenSignal`, the same focus
lock that documents' `openDialog` uses, so closing the dialog returns focus to
Share. It also releases the lock without moving focus if the button unmounts
while the dialog is open (access revoked, record merged): a lock left held
would stop every later dialog and menu from returning focus.

## How it was found

A dev walk of the CRM pages on desktop and phone, using keyboard checks at
1280 px.

## Prevention

`apps/web/tests/functional/crm-record-unavailable.spec.ts` gets two kinds of
test. Desktop tests render the record's denied fallback in a split with a live
hotkey scope, and assert that **Back to view** is focused as it opens and that
Escape, Enter and a click all go back, and that a denied record in a background
split leaves focus alone. Desktop company and person tests open the
real Share dialog by keyboard, press Cancel, and assert focus is on Share. All
of these fail on the merge-base.

## Prior art

- [#542](https://github.com/macro-inc/macro-internal/pull/542)
  `postmortems/2026/2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md`:
  the same root cause, a CRM dialog opened from a signal with no Kobalte
  trigger. Its opener unmounted, so it focused a ref in `onCloseAutoFocus`.
  Share's opener stays mounted, so the documents' focus lock is enough and the
  shared `ShareDialogFrame` is left alone.
- [#14449](https://github.com/macro-inc/macro/pull/14449)
  `postmortems/2026/2026-12-07-pr14449-give-the-keyboard-back-after-the-turn-off-confirmation.md`:
  a signal-opened dialog that remembers its opener and refocuses it on close.
- [#221](https://github.com/macro-inc/macro/pull/221)
  `postmortems/2025/2025-11-19-pr221-restore-focus-issue-on-createcontrolledopensignal.md`:
  `createControlledOpenSignal` must take its snapshot before the open state
  changes. It does, and this fix relies on that order.
- [#13745](https://github.com/macro-inc/macro/pull/13745)
  `postmortems/2026/2026-12-04-pr13745-keep-a-file-s-name-and-menu-above-its-unavailable-panel-on-desktop.md`:
  a fallback that replaces a view's content has to bring the controls that
  content owned.
- [#7032](https://github.com/macro-inc/macro/pull/7032)
  `postmortems/2026/2026-09-26-pr7032-escape-in-an-open-email-thread-returns-to-the.md`:
  Escape goes back to the list a detail was opened from when there is nothing
  else to unwind.
