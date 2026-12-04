---
pr: 3725
title: "fix(icon): Add new files icon and swap it into the unified filter dropdown"
date: 2026-06-02
area: "icon"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/core/component/EntityIcon.tsx"
  - "js/app/packages/icon/wide-files.svg"
severity: user-facing
source: enriched
---

# fix(icon): Add new files icon and swap it into the unified filter dropdown

[#3725](https://github.com/macro-inc/macro/pull/3725), merged 2026-06-02.

## Symptom

The Files filter showed the generic unknown-file icon.

## Root cause

The Files entry in `unified-filter-dropdown.tsx` requested the `unknown` target type.

## Fix

Add a `files` icon configuration to `js/app/packages/core/component/EntityIcon.tsx` and use it for the Files filter in the unified dropdown.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
