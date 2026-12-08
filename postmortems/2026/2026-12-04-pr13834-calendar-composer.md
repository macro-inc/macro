---
pr: 13834
title: "fix(calendar): complete composer interactions and live draft movement"
date: 2026-12-04
area: "calendar"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/calendar"
  - "apps/web/src/features/calendar-view"
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
severity: user-facing
source: written
---

# fix(calendar): complete composer interactions and live draft movement

[#13834](https://github.com/macro-inc/macro/pull/13834).

## Symptom

Opening the guest group required a second press to reach its picker. The desktop composer retained extra header spacing. Changing a draft's dates did not move the desktop grid selection or its floating anchor. New events forgot the last selected call type.

## Root cause

The summary and guest picker had separate open states. The header's fixed height, parent gap, and body inset accumulated. Only the phone Day draft had a form-to-grid binding; desktop creation kept the original FullCalendar selection and edits retained their original chip anchor. There was no persisted conference preference, and generated defaults were indistinguishable from explicit choices at the opening boundary.

## Fix

Open the picker with its group, keep natural-height desktop chrome, and consolidate guest permissions into checkmarked menus. Bind each composer to a transient occurrence projection, keep authoritative query data separate, follow its date across period boundaries, and remeasure the real chip anchor after grid replacement. Animate the popover position without remounting the editor; skip motion for reduced-motion users and direct dragging.

Persist reusable call choices per user in the existing browser calendar preferences. Only generated defaults opt in. Reconcile unsupported defaults when calendar capabilities arrive without changing explicit choices, other edits, or the remembered preference. No general server preference API exists for this setting.

## Design audit

The comparison uses the F3 476px specification, original calendar design, and subsequent settled changes. Browser and device appearance were not checked in this change.

| Area | Before this change | Result |
| --- | --- | --- |
| 476px card, rounded surface, pane collision constraints | Implemented | Retained |
| Natural header, no header/body gap or top inset | Missing | Fixed |
| Independent, session-local expanding groups | Implemented | Retained |
| First-press guest picker and search focus | Missing | Fixed |
| Filled guest control rather than ghost action | Implemented after group expansion | Retained |
| Per-person desktop chips and hover-only removal | Intentionally replaced by the later single-multiselect decision | Kept the single selector; did not restore obsolete chips |
| Guest permissions in one checkmarked menu | Missing | Added; phone expands inline |
| Plain description/location, dim placeholders, bounded internal scrolling | Implemented | Retained |
| Mention-aware description placeholder | Missing | Added using the existing “@mention anything” wording and calendar i18n |
| No trailing ellipses on ordinary field labels | Implemented | Retained |
| Shared all-day switch, short timezone labels, clock behavior | Implemented | Retained, including later timezone fixes |
| More options appended at the end | Superseded by F3 summary groups | Did not restore the obsolete toggle |
| Custom repeat dialog / same-sheet phone page | Implemented | Retained |
| Pinning replaces the left sidebar and preserves the editor | Implemented | Retained |
| Three-line F3 title | Intentionally superseded by the later single-line-title correction | Retained the current title behavior |
| Separate agent and phone composition over shared fields | Implemented | Retained |
| Live create/edit occurrence and anchor movement | Missing outside the phone Day binding | Added without writing unsaved state to the cache |
| Remembered call preference | Missing | Added per user; explicit event/draft choices win |
| Call row redesign | Deferred separately | Appearance unchanged |
| Recent create queue, keyboard, and translated UI behavior | Implemented | Retained |

## How it was found

Code and supplied-design review traced the mounted composer, FullCalendar selection, popup placement, and split-registration paths. Independent reviews identified missing phone prop forwarding and the need to remeasure replacement chips after a view change.

## Prevention

Existing unit suites cover immutable draft projection, cancellation rollback, per-user preference persistence, explicit-choice precedence, and late capability reconciliation without losing edits. Existing calendar, composer, timezone, and split tests remain in place. Browser-only placement, focus, and animation checks were deliberately not run; connected runtime traces were not verified.

## Prior art

- [#6048](https://github.com/macro-inc/macro/pull/6048): Keep the guest picker inside the composer's focus boundary.
- [#7510](https://github.com/macro-inc/macro/pull/7510): Keep nested menus in the dialog scope without clipping or competing Escape handling.
- [#12315](https://github.com/macro-inc/macro/pull/12315): Preserve restricted existing conference choices and replacement confirmation.
- [#13722](https://github.com/macro-inc/macro/pull/13722): Replace a chip anchor reactively without remounting its open surface.
- [#13769](https://github.com/macro-inc/macro/pull/13769): Key open details by selection, not changing occurrence identity.
- [#13753](https://github.com/macro-inc/macro/pull/13753): Preserve translated composer and agent-draft behavior.
- [#13764](https://github.com/macro-inc/macro/pull/13764): Preserve queued creation and optimistic occurrence lifetime.
- [#13680](https://github.com/macro-inc/macro/pull/13680): Preserve keyboard focus transfer across folded composer fields.
