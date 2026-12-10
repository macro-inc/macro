---
pr: 783
title: "fix(ui): don't ring a clicked Button when a key is pressed afterwards"
date: 2026-12-10
area: "ui"
crates:
  - "apps/web"
paths:
  - ".agents/rules/web/ui-primitives.md"
  - "apps/web/src/components/app/mobile/CustomizeDock.tsx"
  - "apps/web/src/components/ui/components/Badge.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/features/agents-view/views/shared/phone-conversation-row/phone-conversation-row.tsx"
  - "apps/web/src/features/crm/components/contact-linkedin-property.tsx"
  - "apps/web/src/features/crm/components/contact-role-property.tsx"
  - "apps/web/src/features/crm/components/record-value-row.tsx"
  - "apps/web/src/features/meetings/views/meeting-invite.tsx"
  - "apps/web/src/features/meetings/views/meeting-page.tsx"
  - "apps/web/src/index.css"
  - "apps/web/src/index.tsx"
  - "apps/web/src/lib/core/mobile/inputModality.ts"
  - "apps/web/tests/functional/button-group-focus.spec.ts"
  - "apps/web/tests/functional/button-group-focus/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr783-don-t-ring-a-clicked-button-when-a-key-is-pressed-afterwards.md"
severity: user-facing
source: written
---

# fix(ui): don't ring a clicked Button when a key is pressed afterwards

[#783](https://github.com/macro-inc/macro-internal/pull/783).

## Symptom

Buttons across the web app showed a grey ring that was not there before. It
appeared on a button the user had clicked as soon as any key was pressed (a
hotkey, Shift, Cmd), and on value buttons and property pill triggers the same way.

## Root cause

#12374 replaced the shared Button's `focus-visible:outline-hidden` with a
visible 2px `outline-edge-focus` outline. #14940 and #237 gated it on the
`keyboard:` variant, which reads only the latest input (`data-modality`).
A clicked button keeps focus, and any later keydown makes Chromium match
`:focus-visible` on it and sets the modality to keyboard, so the outline drew
on a control that focus reached by mouse.

## Fix

`trackInputModality()` (moved from `index.tsx` into `@core/mobile/inputModality`)
also records the modality focus arrived with (`data-focus-modality`, on
`focusin`), and keeps it when the window's return refocuses the same
element. A `keyboard-focus` variant, declared before `keyboard` so callers'
`keyboard:` overrides still win, requires both to be the keyboard. Button's
outline, the `value` ring, badge-trigger rings and the Button callers that
draw their own ring use it.

## How it was found

A user report of the new ring, then reproduced in Chromium on the shared
Button fixture: click, then press Shift.

## Prevention

`apps/web/tests/functional/button-group-focus.spec.ts` clicks Buttons and a
badge trigger, presses a key, and asserts no outline or ring; it also covers
a window blur and return, and that Tab still marks the next control. It fails
without the fix. `ui-primitives.md` names the variant for clicked controls.

## Prior art

- #12374: added the shared Button focus outline that this ring is.
- #14940 `postmortems/2026/2026-12-08-pr14940-button-group-focus-outline.md`: gated ButtonGroup segments on keyboard modality.
- #237 `postmortems/2026/2026-12-09-pr237-button-focus-outline-modality.md`: gated Button and badge triggers on `keyboard:`, which still leaks after a click and a key.
