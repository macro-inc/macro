---
pr: 237
title: "fix(ui): gate Button and badge trigger focus outlines on keyboard modality"
date: 2026-12-09
area: "ui"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/app/mobile/CustomizeDock.tsx"
  - "apps/web/src/components/ui/components/Badge.tsx"
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/components/ui/components/ButtonGroup.tsx"
  - "apps/web/src/features/agents-view/views/shared/phone-conversation-row/phone-conversation-row.tsx"
  - "apps/web/src/features/calendar/components/call/CalendarCallPresentation.tsx"
  - "apps/web/src/features/calendar/components/call/CallEditor.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerMenu.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerTimeZone.tsx"
  - "apps/web/src/features/calendar/components/composer/rows/ComposerGuestsGroup.tsx"
  - "apps/web/src/features/calendar/components/composer/rows/ComposerSummary.tsx"
  - "apps/web/src/features/calendar/components/composer/when/WhenDate.tsx"
  - "apps/web/src/features/crm/components/contact-linkedin-property.tsx"
  - "apps/web/src/features/crm/components/record-value-row.tsx"
  - "apps/web/src/features/meetings/views/meeting-invite.tsx"
  - "apps/web/src/features/meetings/views/meeting-page.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/tests/functional/button-group-focus.spec.ts"
  - "apps/web/tests/functional/button-group-focus/fixture.tsx"
severity: user-facing
source: written
---

# fix(ui): gate Button and badge trigger focus outlines on keyboard modality

[#237](https://github.com/macro-inc/macro-internal/pull/237).

## Symptom

Opening a standalone button or property pill whose menu contains a search input (such as the empty Project pill, Priority pill, Status pill, Due pill, Team pill, or Assign to agent pill), typing in the search input, and dismissing the menu by clicking outside with the mouse left a 2px inset focus outline (plus `badgeTriggerClasses`'s accent focus ring) stuck on the trigger even though the dismiss was a mouse click.

## Root cause

When a popup closes on pointer-down outside after its search `<input>` received keystrokes, the browser's `:focus-visible` heuristic still treats programmatic focus restoration onto the trigger button as `:focus-visible` while Macro's capture-phase `mousedown` listener has already switched `document.documentElement.dataset.modality` to `"mouse"`. `Button`'s base recipe (`Button.tsx`) and `badgeTriggerClasses` (`Badge.tsx`) drew their focus outline, muted-text focus color, and accent ring on plain `focus-visible:` instead of `keyboard:focus-visible:`.

## Fix

Gated `Button`'s base inset focus outline, forced-colors outline, and muted-text focus highlight (`Button.tsx`), plus `badgeTriggerClasses`'s accent focus ring (`Badge.tsx`), on `keyboard:focus-visible:` so focus indicators show only under keyboard modality (and before any pointer input) while mouse and touch dismissals leave no outline or halo. Removed the now-redundant modality override from `ButtonGroup.Button` (`ButtonGroup.tsx`) and updated `Button` callers that override focus outline, ring, or muted-text focus color (calendar composer triggers, `CustomizeDock`, `meeting-page`, `meeting-invite`, `phone-conversation-row`, `EntityCollectionProperty`, `contact-linkedin-property`, `record-value-row`) to use `keyboard:focus-visible:` so `tailwind-merge` resolves overrides cleanly without CSS-order drift.

## How it was found

Follow-up audit after [#14940](https://github.com/macro-inc/macro/pull/14940), reproduced in a browser on dev across standalone property pills and `Assign to agent`.

## Prevention

Extended `apps/web/tests/functional/button-group-focus.spec.ts` to assert keyboard, mouse, and touch modality behavior on standalone `Button` across variants (`primary`, `secondary`, `ghost`, `outline`, `danger`, `value`), muted text color preservation on `secondary`, opt-out via `keyboard:focus-visible:outline-none`, and `badgeTriggerClasses` (`secondary` and `violet`) outline and ring gating.

## Prior art

- [#14940](https://github.com/macro-inc/macro/pull/14940) `postmortems/2026/2026-12-08-pr14940-button-group-focus-outline.md`: introduced the `keyboard:focus-visible:` modality gate on `ButtonGroup.Button` after observing Chrome `:focus-visible` propagation on mouse outside-click.
- [#12374](https://github.com/macro-inc/macro/pull/12374): added the shared `focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-edge-focus` outline to `Button`.
