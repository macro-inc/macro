---
pr: 13780
title: "fix(activity): keep the record on a narrow Activity screen's property changes"
date: 2026-12-04
area: "activity"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/activity/components/activity-timeline-row.tsx"
  - "apps/web/src/features/activity/components/entity-mention.tsx"
  - "apps/web/src/features/activity/components/property-change.tsx"
  - "apps/web/src/features/activity/primitives/options-below.ts"
  - "apps/web/src/features/activity/primitives/values-below.ts"
  - "apps/web/src/features/activity/views/activity-timeline-row.tsx"
  - "apps/web/src/features/activity/views/my-activity-view.tsx"
  - "apps/web/src/features/crm/browser-test/merge-activity.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.tsx"
  - "docs/agent-guide/activity.md"
  - "postmortems/2026/2026-12-04-pr13780-keep-the-record-on-narrow-activity-property-changes.md"
severity: user-facing
source: written
---

# fix(activity): keep the record on a narrow Activity screen's property changes

[#13780](https://github.com/macro-inc/macro/pull/13780), merged 2026-12-04.

## Symptom

On a phone, and in narrow splits, a property change on the Activity screen
cut off the record it was made on: "You changed [d… to Nor… · 2 changes",
with nothing after "to". In a 680px split only the record's icon was left.
Every record type was affected (task rows read "on ○ .").

## Root cause

The row gave way in a fixed order set when the property phrase moved into the
line (#13718): the record's name had a zero flex basis and a 3ch floor, so it
shrank to its icon before the property name or the value gave up anything,
and the line then clipped what was left at its edge. Under that, a phone line
has no room for all three: at 390px the sentence keeps 181px after the actor,
the count and the time, and the property name, a value and the record, each
at a few letters, need about 245px. A floor for the record alone fixes splits
of 480px and wider but not a phone.

## Fix

On a narrow Activity screen (the existing switch: a feed under 640px, or
touch), every property change lists its values under its line, so the line
holds the property name and the record. Wherever the line stays inline, the
record keeps a floor of its icon and 6ch, the floor a value keeps (a name of
up to 8 letters never truncates); the property name gives way first, then
the value and the record share the rest.
The fallback record chip is capped at its box so a cut name ends in an
ellipsis.

## How it was found

The preview walk of #13767: on a 390px phone, the new "on <person>" never
appeared, because the record was the first thing the line dropped.

## Prevention

Browser tests on the narrow screen (a phone and a 400px split) check that a
short value and a long option are listed under the line while the line keeps
the record's icon and first letters, at 390px and 360px, with no word drawn
over another; an Activity card at 480px checks the inline floor. They fail on
main. The fixture now loads the app's font, so the widths they assert are the
widths people see. Measuring the floors against a phone line before deciding a give-way
order would have shown that a floor alone couldn't fit.

## Prior art

- [#13718](https://github.com/macro-inc/macro/pull/13718): moved the property phrase into the line and set the give-way order (name, then value, record first of all), and lists several options under the line on a narrow screen, the switch this change widens to every value.
- [#13767](https://github.com/macro-inc/macro/pull/13767): named CRM records in Activity, which made the missing record visible on phones.
