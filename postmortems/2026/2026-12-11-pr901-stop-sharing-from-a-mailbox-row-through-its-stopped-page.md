---
pr: 901
title: "fix(crm): stop sharing from a mailbox row through its stopped page"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/email-privacy-mailboxes.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/functional/crm-multi-inbox.spec.ts"
  - "apps/web/tests/functional/crm-multi-inbox/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr901-stop-sharing-from-a-mailbox-row-through-its-stopped-page.md"
severity: user-facing
source: written
---

# fix(crm): stop sharing from a mailbox row through its stopped page

[#901](https://github.com/macro-inc/macro-internal/pull/901).

## Symptom

With selective sharing and the multi-inbox list on, Stop sharing on a row of Settings → CRM's mailbox list stopped in one click and stayed on the list. The question about removing what only that mailbox added, which the section's copy promises, came only if a background count found records, with nothing shown while it counted. A row's **View rules** button was named "Change sharing for …".

## Root cause

The stop handler took two paths. Without a focus target it opened the stopped page, which shows the check and asks there; the list rows passed their own Stop button as a focus target, so they took the other path and asked over the list, returning focus to a button the stop removes. The stopped page could not simply open for a row's mailbox, because selecting another mailbox remounts the policy pages, and the remount ran the cleanup that drops a pending count. The View rules button reused Change's label key whatever its text.

## Fix

Every stop in the selective view now opens that mailbox's stopped page. The component that owns the page and the selected mailbox also owns the stopped page's Back ref and drops a pending count when the page changes away from the stopped page, so a remount keeps it. The View rules button has its own accessible name.

## How it was found

A dev walk of the CRM mailbox list: stopping a mailbox from its row, and comparing a row button's visible label with its accessible name.

## Prevention

Browser specs in the multi-inbox suite stop an own mailbox and a shared inbox from their rows, expect each stopped page, the admin question over it and focus on its Back, and check the View rules name; both fail on main.

## Prior art

- [#895](https://github.com/macro-inc/macro-internal/pull/895) (`postmortems/2026/2026-12-11-pr895-show-shared-inbox-copy-after-crm-sharing-stops-and-ask-to-share-in-the-app.md`): the stopped page is the stop outcome that counts and asks.
- [#520](https://github.com/macro-inc/macro-internal/pull/520) (`postmortems/2026/2026-12-10-pr520-hide-the-saved-status-while-sharing-stops-and-name-rules-without-a-kind.md`): the stop is its own write path; check what each of its paths leaves behind.
- [#760](https://github.com/macro-inc/macro-internal/pull/760) (`postmortems/2026/2026-12-10-pr760-show-each-shared-mailboxs-remove-on-its-row.md`): the sibling row action in the same list, named for its mailbox, with focus kept on something still there.
- [#13735](https://github.com/macro-inc/macro/pull/13735) (`postmortems/2026/2026-12-04-pr13735-return-focus-after-the-stage-confirmations-and-label-reset-s-confirm-reset.md`) and [#542](https://github.com/macro-inc/macro-internal/pull/542) (`postmortems/2026/2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md`): a dialog closing should return focus to a target that survives the action.
- [#13065](https://github.com/macro-inc/macro/pull/13065) (`postmortems/2026/2026-12-02-pr13065-name-the-composers-discard-and-attach-buttons.md`): a control's accessible name matches its visible text.
