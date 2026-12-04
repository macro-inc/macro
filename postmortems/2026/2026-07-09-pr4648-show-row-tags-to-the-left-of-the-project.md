---
pr: 4648
title: "fix(tags): show row tags to the left of the project breadcrumb"
date: 2026-07-09
area: "tags"
crates: []
paths:
  - "js/app/packages/entity/src/composed/list-entity/wide-layout.tsx"
severity: user-facing
source: enriched
---

# fix(tags): show row tags to the left of the project breadcrumb

[#4648](https://github.com/macro-inc/macro/pull/4648), merged 2026-07-09.

## Symptom

Tags on document, email, and chat rows could appear to the right of their project
breadcrumb.

## Root cause

The prior tag placement applied to project rows. `WideLayout` rendered the breadcrumb
before the row's metadata slot for project-contained entities.

## Fix

`js/app/packages/entity/src/composed/list-entity/wide-layout.tsx` moves
`ProjectBreadCrumb` to the end of the row metadata. Tags now render to its left for
contained entities.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4611](https://github.com/macro-inc/macro/pull/4611): Placed tags before the breadcrumb on project rows.
