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
  - "apps/web/src/features/activity/primitives/options-below.ts"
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

Where the line is narrow (the side panel, and an Activity screen narrower
than 640px or on touch), a change to several options ends its line at the
property name and lists the values under it, a line each for from and to, as
a merge lists its dropped values. A wide Activity screen and the AI tool cards
show one option's pill and a "+N" count, styled like the filter chips'
overflow count, with a shared tooltip naming every option and screen-reader
text naming the rest; a long first option keeps a few letters however short
the line. Each side leads with an option the other side lacks, so adding one
option names it rather than the oldest pick. The screen's property name now
gives way first, as the panel's does. The phrase's words sit in the line
itself rather than in a box of their own, so on a narrow line each keeps its
floor (the name 3ch, a long value 6ch) and the line clips at its right edge;
an earlier version let the phrase box shrink below its words, and a long
single option drew over the "on" after it.

## How it was found

The dev check of #13639, with a throwaway multi-select of four long options on
a person. The overlap came from this PR's own dev walk: a long property name
with a long single option on a phone's Activity screen.

## Prevention

Browser tests at desktop and phone width: the side panel lists four long
options whole under the line and both sides of an added option; a wide
Activity screen shows the first option's letters and a whole "+3" whose
tooltip names every option, and names an added option; a narrow screen (a
phone, a 400px split) lists the options under the line and keeps a single
value whole while a long property name gives way; a narrow AI tool card keeps
the first option's letters; a long single option keeps its letters on a 390px
and a 360px screen. Each fails on main. A last test narrows the screen, the
split and the card step by step (to 300px and 260px) and checks that no word of
any line draws over the next.

## Prior art

- [#13639](https://github.com/macro-inc/macro/pull/13639) postmortems/2026/2026-12-04-pr13639-wrap-merged-addresses-and-keep-property-values-in-activity.md: made the property name give way so a single new value keeps its width; multi-option values were left as they were.
