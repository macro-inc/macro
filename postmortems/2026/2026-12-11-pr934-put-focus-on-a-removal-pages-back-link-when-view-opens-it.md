---
pr: 934
title: "fix(crm): put focus on a removal page's back link when View opens it"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/mailbox-removal-settings.tsx"
  - "apps/web/src/features/crm/views/crm-settings.test.tsx"
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "postmortems/2026/2026-12-11-pr934-put-focus-on-a-removal-pages-back-link-when-view-opens-it.md"
severity: user-facing
source: written
---

# fix(crm): put focus on a removal page's back link when View opens it

[#934](https://github.com/macro-inc/macro-internal/pull/934).

## Symptom

In Settings → CRM, pressing a Trash removal's View opened that removal's page with keyboard focus on the page body, so the next Tab started from the top of the app instead of on the page.

## Root cause

View swaps the whole settings page for the removal's page. The View that held focus goes away with the settings page, and the removal's page gave nothing focus when it opened.

## Fix

Pressing View marks the removal page's CRM back link to take focus once it connects, unless the person has already moved focus elsewhere, and leaving the page clears that mark. A page kept across a remount doesn't take focus. `SettingsPage` gains a `backRef` for its back link, whose tint now waits for keyboard input like `Button`'s, since iOS paints a scripted focus after a tap as keyboard focus.

## How it was found

A preview check of the reverse direction (#926), at desktop and phone.

## Prevention

`crm-settings.test.tsx`: View puts focus on the page's back link (fails without the fix); focus the person moved before the page showed stays put; a page restored across a remount takes no focus.

## Prior art

- [#926](https://github.com/macro-inc/macro-internal/pull/926) (`postmortems/2026/2026-12-11-pr926-return-focus-to-a-removals-view-when-its-trash-page-goes-back.md`): the other direction of the same swap; Back returns focus to the View.
- [#909](https://github.com/macro-inc/macro-internal/pull/909) (`postmortems/2026/2026-12-11-pr909-focus-back-when-sharing-stops-and-keep-a-stopping-row-on-stopping.md`): the stopped-sharing page puts focus on its Back when the control that opened it goes away, unless the person moved focus; the same shape here.
- [#616](https://github.com/macro-inc/macro-internal/pull/616) (`postmortems/2026/2026-12-10-pr616-give-the-no-access-record-page-a-way-back-and-return-focus-to-share.md`): a page that replaces the focused control gives focus to its own way back.
