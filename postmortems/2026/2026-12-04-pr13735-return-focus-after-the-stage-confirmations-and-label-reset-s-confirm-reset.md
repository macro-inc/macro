---
pr: 13735
title: "fix(crm): return focus after the stage confirmations and label Reset's confirm Reset"
date: 2026-12-04
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/browser-test/stage-settings.tsx"
  - "apps/web/src/features/crm/browser-test/stage-settings.html"
  - "apps/web/src/features/crm/browser-test/stage-settings.browser.e2e.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: written
---

# fix(crm): return focus after the stage confirmations and label Reset's confirm Reset

[#13735](https://github.com/macro-inc/macro/pull/13735), merged 2026-12-04.

## Symptom

In CRM settings, closing the Reset default stages or Delete stage confirmation
with Escape, Cancel or the phone drawer's close button left keyboard focus on
the settings shell instead of the button that opened it, on desktop and phone.
After a confirmed delete or reset focus fell to the page body. On a 390 px
phone the Reset confirmation's "Reset to defaults" label filled its button
edge to edge.

## Root cause

Both confirmations are the shared controlled `ConfirmDialog`, opened from plain
buttons that set an open signal. Kobalte's dialog returns focus only to its
`Dialog.Trigger`, which these have none of, and the phone drawer restores focus
only when given `onCloseAutoFocus`. After a confirmed change the opener is gone
(the row is deleted, Reset gives way to Customize), so even a restore to it had
nothing to land on. The confirm label repeated the opener's long wording.

## Fix

`crm-settings.tsx` passes `onCloseAutoFocus` to both confirmations. It focuses,
after the dialog's own restore, the first target still on the page and
enabled: the opener, then the next stage's Delete or Reset to defaults after a
delete, or Customize after a reset. The section holds refs to those buttons.
The confirm label is now "Reset". The shared `ConfirmDialog` is unchanged.

## How it was found

A dev verification walk of the CRM settings stage section with the keyboard,
on desktop and phone emulation.

## Prevention

`stage-settings.browser.e2e.ts` renders the real stages section over injected
CRM sources and checks focus after Escape, Cancel, the phone Close button and
confirmed deletes and resets, plus that the Reset label fits its button, at
1280 and 390 px. jsdom cannot cover this: the dialog stays mounted waiting for
an exit animation, so focus never moves.

## Prior art

- [#13621](https://github.com/macro-inc/macro/pull/13621): a confirm opened from a button with no `Dialog.Trigger` had nothing to hand focus back to; it remembered the opener and focused it on close, with a browser test.
- [#13278](https://github.com/macro-inc/macro/pull/13278): CRM merge dismissal restored focus to the split because it never captured its opener; `returnFocusToOpener` refocuses it if still connected.
- [#8731](https://github.com/macro-inc/macro/pull/8731): a dialog opened without a trigger element has no default focus target; pass the opener in and restore on dismissal.
- [#221](https://github.com/macro-inc/macro/pull/221): snapshot the opener before setting the open signal, not after.
