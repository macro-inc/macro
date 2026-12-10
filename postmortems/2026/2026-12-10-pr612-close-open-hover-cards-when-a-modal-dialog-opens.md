---
pr: 612
title: "fix(ui): close open hover cards when a modal dialog opens"
date: 2026-12-10
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Dialog.tsx"
  - "apps/web/src/components/ui/components/ImperativeDialog.test.tsx"
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "postmortems/2026/2026-12-10-pr612-close-open-hover-cards-when-a-modal-dialog-opens.md"
severity: user-facing
source: written
---

# fix(ui): close open hover cards when a modal dialog opens

[#612](https://github.com/macro-inc/macro-internal/pull/612).

## Symptom

When a hover card (such as a sender avatar card, mention preview, or entity preview) was open and a modal dialog was opened from the keyboard (such as Cmd+K, the create menu, or the keyboard shortcuts sheet), the hover card stayed open on top of the dialog and its blurred backdrop until the pointer moved, covering dialog results.

## Root cause

`HoverCard` (`apps/web/src/lib/core/component/HoverCard.tsx`) portals its content at `z-tool-tip` (200) so cards opened inside dialogs stack above `z-modal` (110). Kobalte's `HoverCard` ignores `onFocusOutside` and only closes on pointer leave, outside pointer-down, or outside scroll, so opening a modal dialog via keyboard never dismissed already-open hover cards. Additionally, closing a modal dialog removes its scrim under a stationary pointer, causing browsers to fire a synthetic `pointerenter` that reopens the trigger underneath.

## Fix

Tracked all open hover cards and open modal dialogs in `HoverCard.tsx`, exporting `registerOpenDialog` for `Dialog` (`Dialog.tsx`, both desktop and drawer variants) to dismiss existing hover cards immediately on open and block pending background `openDelay` timers while the dialog is open. Hover cards whose root trigger sits inside the topmost open dialog still open above it. Added a document-level `focusin` check for raw modal Kobalte dialogs (such as the create launcher) and a pointer-movement guard on dialog close so synthetic `pointerenter` events under a stationary cursor do not reopen a dismissed card until the pointer moves again.

## How it was found

User report reproduced locally against development on desktop Chrome across `1440x900` and `1440x700` viewports.

## Prevention

Added regression tests in `apps/web/src/components/ui/components/ImperativeDialog.test.tsx` covering dialog-open dismissal, synthetic reopen suppression after close and reopening after pointer movement, pending `openDelay` suppression while a dialog is open, cards opened inside a dialog and dismissed by a stacked dialog, and raw modal Kobalte dialogs.

## Prior art

- [#3399](https://github.com/macro-inc/macro/pull/3399) `postmortems/2026/2026-05-20-pr3399-hover-card-z-index.md`: set `HoverCard` content to `z-tool-tip` so cards opened from inside modals render above modal content.
- [#10364](https://github.com/macro-inc/macro/pull/10364) `postmortems/2026/2026-11-12-pr10364-keep-the-delete-dialog-from-opening-a-file.md`: prevented initial dialog focus from opening a hover card on mount.
- [#1287](https://github.com/macro-inc/macro/pull/1287) `postmortems/2026/2026-02-03-pr1287-force-mount-hover-card-open.md`: added `forceMount` retention when nested previews are open inside a hover card.
