---
pr: 926
title: "fix(crm): return focus to a removal's View when its Trash page goes back"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/mailbox-removal-settings.tsx"
  - "apps/web/src/features/crm/views/crm-settings.test.tsx"
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.test.tsx"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.tsx"
  - "postmortems/2026/2026-12-11-pr926-return-focus-to-a-removals-view-when-its-trash-page-goes-back.md"
severity: user-facing
source: written
---

# fix(crm): return focus to a removal's View when its Trash page goes back

[#926](https://github.com/macro-inc/macro-internal/pull/926).

## Symptom

In Settings → CRM, pressing Enter on the CRM back link of a removal's page (opened from that removal's View in the Trash) returned to the settings page with keyboard focus on the page body, so the next Tab started from the top.

## Root cause

The settings view swaps the whole page for the removal's page and back. The back link that held focus unmounts with the page, and nothing recorded which View had opened it, so the rebuilt Trash list had no element to hand focus to. The overview is also built twice on the way back: once around a skeleton while the email contribution settings load, then again once they have, which replaces the Trash list. The first version of this fix let the View take focus once, so the skeleton copy's View took it and lost it 330 ms later; the preview showed this and the unit test, whose mock built the overview once, did not.

## Fix

The settings view keeps the id of the removal whose page went back until the person presses a key or the pointer, or scrolls. Each copy of that removal's View takes focus when it connects, and scrolls into sight, since the Trash sits below the fold. It doesn't take focus if the person has already moved focus elsewhere. Restore all leaves the page through its own callback, which marks no View, because the restored removal leaves the list once it refreshes.

## How it was found

A keyboard walk of the CRM Trash; the overview built twice was found on the PR's preview.

## Prevention

`crm-settings.test.tsx` mounts the real settings view, with an email contribution mock that builds the overview twice as the real one does. Back from the second of two removals focuses that removal's View; a key pressed while the list returns keeps focus where it is; a page left by Restore all focuses no View. The first and last fail without their part of the fix. A mock simpler than the view it stands for hid the double build, so a focus fix in settings gets a run on the preview before review.

## Prior art

- [#909](https://github.com/macro-inc/macro-internal/pull/909) (`postmortems/2026/2026-12-11-pr909-focus-back-when-sharing-stops-and-keep-a-stopping-row-on-stopping.md`): the owner of a swapped-in page marks focus as wanted, and the first matching element to connect takes it unless the person moved focus; the same shape here, in the other direction.
- [#901](https://github.com/macro-inc/macro-internal/pull/901) (`postmortems/2026/2026-12-11-pr901-stop-sharing-from-a-mailbox-row-through-its-stopped-page.md`): a return target has to outlive the swap, so the component that owns the page keeps it, not the rows that remount.
- [#616](https://github.com/macro-inc/macro-internal/pull/616) (`postmortems/2026/2026-12-10-pr616-give-the-no-access-record-page-a-way-back-and-return-focus-to-share.md`): when navigating away, record the opener and refocus it on return.
- [#625](https://github.com/macro-inc/macro-internal/pull/625) (`postmortems/2026/2026-12-10-pr625-keep-keyboard-focus-on-a-record-s-archive-after-a-refused-save.md`): restore focus only when nothing else holds it.
