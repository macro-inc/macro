---
pr: 13718
title: "fix(activity): show one option and a +N count for a multi-select change"
date: 2026-12-04
area: "activity"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/activity/components/property-change.tsx"
  - "apps/web/src/features/crm/browser-test/merge-activity.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.tsx"
  - "docs/agent-guide/activity.md"
  - "postmortems/2026/2026-12-04-pr13718-show-one-option-and-a-count-for-a-multi-select-change.md"
severity: user-facing
source: written
---

# fix(activity): show one option and a +N count for a multi-select change

[#13718](https://github.com/macro-inc/macro/pull/13718), merged 2026-12-04.

## Symptom

In an entity's Activity side panel, a change to a multi-select with several
long options read "You changed Regions to ( )( )( )( ) · 6 changes": four
empty pills on desktop, one letter each on a phone.

## Root cause

A property change rendered every option as a pill, each allowed to shrink to
nothing, so when the row ran short every pill gave up its text at once. #13639
let the property name give way first, which fixed a single value but left no
room for four long pills.

## Fix

A change to several options shows one option's pill and a "+N" count, styled
like the filter chips' overflow count. Each side leads with an option the other
side lacks, so adding one option names it rather than the oldest pick. The
options behind the count are named for screen readers.

## How it was found

The dev check of #13639, with a throwaway multi-select of four long options on
a person.

## Prevention

Browser tests at desktop and phone width: a run of four picks shows the first
option's letters, a whole "+3" inside the row and the rest for screen readers
only (fails on main), and adding one option to another names the one added.

## Prior art

- [#13639](https://github.com/macro-inc/macro/pull/13639) postmortems/2026/2026-12-04-pr13639-wrap-merged-addresses-and-keep-property-values-in-activity.md: made the property name give way so a single new value keeps its width; multi-option values were left as they were.
