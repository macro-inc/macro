---
pr: 1875
title: "fix(icon): update some animated icons"
date: 2026-03-10
area: "icon"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/macro-icons/wide/animating/email.tsx"
  - "js/app/packages/macro-icons/wide/animating/filter.tsx"
  - "js/app/packages/macro-icons/wide/animating/search.tsx"
  - "js/app/packages/macro-icons/wide/animating/sidebar.tsx"
  - "js/app/packages/macro-icons/wide/animating/sort.tsx"
  - "js/app/packages/macro-icons/wide/filter.svg"
  - "js/app/packages/macro-icons/wide/sort.svg"
severity: user-facing
source: enriched
---

# fix(icon): update some animated icons

[#1875](https://github.com/macro-inc/macro/pull/1875), merged 2026-03-10.

## Symptom

The animated email icon needed smoother transitions.

## Root cause

_not recorded_

## Fix

Reimplement the email animation in `macro-icons/wide/animating/email.tsx` with the Web Animations API. Rework the search and sort animations and wire animated icons into the sidebar and Soup preview controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
