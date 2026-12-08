---
pr: 13818
title: "fix(activity): end a cut record name in an ellipsis on narrow Activity lines"
date: 2026-12-04
area: "activity"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/activity/primitives/record-fit.ts"
  - "apps/web/src/features/activity/components/activity-timeline-row.tsx"
  - "apps/web/src/features/activity/components/property-change.tsx"
  - "apps/web/src/features/activity/core/describe-action.ts"
  - "apps/web/src/features/activity/core/describe-action.test.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.tsx"
  - "docs/agent-guide/activity.md"
severity: user-facing
source: written
---

# fix(activity): end a cut record name in an ellipsis on narrow Activity lines

[#13818](https://github.com/macro-inc/macro/pull/13818).

## Symptom

On a phone's Activity screen, a CRM record's name on a property change could be cut with no ellipsis. It read as a whole name ("Sam" for "Sam Rivera") or as a fragment cut mid-letter.

## Root cause

An Activity line that can't hold every word's floor clips at its right edge, and the record comes last. #13780 gave the record a width floor (`recordFloor`) so it never vanished. When the line lacked room even for that floor, the edge cut through the record's box and took the ellipsis with it. The mention truncated correctly inside its box; the line's clip was cutting the box. On rows with a count ("· 4 changes") or a deleted property ("a property"), the line ran short at common phone widths.

## Fix

`createRecordFit` lowers the record's floor by what the line lacks, so the name truncates inside the line and ends in "…". It stops at the record's icon, a letter and the ellipsis: a browser keeps a cut text's first letter, so less would clip the ellipsis again. If that still doesn't fit, a run's count drops its word ("· ×4", with the words kept for screen readers). After that, a property's name below its floor, or "a property", shortens, but only when doing so makes room for the record.

## How it was found

A dev check of #13780 on a phone showed a record name cut mid-letter with no ellipsis.

## Prevention

Browser tests in `merge-activity.browser.e2e.ts` cover the narrow Activity screen at 400, 390, 375 and 360px, on desktop and phone. At each width, every record's name or its ellipsis must end inside the line, with room for the ellipsis, and the count's short form must appear only when needed and never be read aloud. A deleted property's run keeps "a property" whole until the record and the count have given way, and a person whose whole name is shorter than the record's floor ("Li") keeps it whole down to 320px, the property's name making room. On main these fail from 400px.

## Prior art

- [#13780](https://github.com/macro-inc/macro/pull/13780) postmortems/2026/2026-12-04-pr13780-keep-the-record-on-narrow-activity-property-changes.md: gave the record a width floor so it stays on the line; a floor in a line that clips at its edge also needs that floor to give way, or the edge cuts it.
- [#11106](https://github.com/macro-inc/macro/pull/11106) postmortems/2026/2026-11-17-pr11106-end-a-cut-desktop-preview-in-an-ellipsis.md: a cut text clipped instead of drawing an ellipsis; check what clips the box, not only the text's own truncation.
