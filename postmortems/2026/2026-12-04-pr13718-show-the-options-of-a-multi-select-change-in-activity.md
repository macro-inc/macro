---
pr: 13718
title: "fix(activity): show the options of a multi-select change in Activity"
date: 2026-12-04
area: "activity"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/activity/components/action-phrase.tsx"
  - "apps/web/src/features/activity/components/activity-timeline-row.tsx"
  - "apps/web/src/features/activity/components/property-change.tsx"
  - "apps/web/src/features/activity/views/activity-timeline-row.tsx"
  - "apps/web/src/features/activity/views/entity-activity-section.tsx"
  - "apps/web/src/features/activity/views/my-activity-view.tsx"
  - "apps/web/src/features/crm/browser-test/merge-activity.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.tsx"
  - "docs/agent-guide/activity.md"
  - "postmortems/2026/2026-12-04-pr13718-show-the-options-of-a-multi-select-change-in-activity.md"
severity: user-facing
source: written
---

# fix(activity): show the options of a multi-select change in Activity

[#13718](https://github.com/macro-inc/macro/pull/13718), merged 2026-12-04.

## Symptom

In an entity's Activity side panel, a change to a multi-select with several
long options read "You changed Regions to ( )( )( )( ) · 6 changes": four
empty pills on desktop, one letter each on a phone. On a phone the Activity
screen cut the same line after the property name, losing the values and the
record it was on.

## Root cause

A property change rendered every option as a pill, each allowed to shrink to
nothing, so when the row ran short every pill gave up its text at once. #13639
let the property name give way first, which fixed a single value but left no
room for four long pills. The Activity screen's line held the property phrase
at its full width, so its name never gave way and the sentence clipped at the
right edge instead.

## Fix

Where the line is narrow (the side panel, and the Activity screen at phone
width), a change to several options ends its line at the property name and
lists the values under it, a line each for from and to, as a merge lists its
dropped values. On a desktop Activity screen it shows one option's pill and a
"+N" count, styled like the filter chips' overflow count; the count's shared
tooltip and screen-reader text name the rest. Each side leads with an option
the other side lacks, so adding one option names it rather than the oldest
pick. The screen's property name now gives way first, as the panel's does.

## How it was found

The dev check of #13639, with a throwaway multi-select of four long options on
a person.

## Prevention

Browser tests at desktop and phone width, all failing on main: the side panel
lists four long options whole under the line and both sides of an added
option; the desktop Activity screen shows the first option's letters, a whole
"+3" with the rest in its tooltip, and names an added option; the phone
Activity screen lists the options under the line and keeps a single value
beside a long property name.

## Prior art

- [#13639](https://github.com/macro-inc/macro/pull/13639) postmortems/2026/2026-12-04-pr13639-wrap-merged-addresses-and-keep-property-values-in-activity.md: made the property name give way so a single new value keeps its width; multi-option values were left as they were.
