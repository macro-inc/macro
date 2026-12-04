---
pr: 4674
title: "fix(themes): refine default light dark themes"
date: 2026-07-09
area: "themes"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/views/companies/company-grid-layout.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/task-grid-layout.tsx"
  - "js/app/packages/channel/Attachments/AttachmentEntityRow.tsx"
  - "js/app/packages/entity/src/composed/list-entity/channel.tsx"
  - "js/app/packages/entity/src/composed/list-entity/wide-layout.tsx"
  - "js/app/packages/theme/constants.ts"
  - "js/app/packages/ui/components/Layer.tsx"
severity: user-facing
source: enriched
---

# fix(themes): refine default light dark themes

[#4674](https://github.com/macro-inc/macro/pull/4674), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`theme/constants.ts` revises the default light and dark color values. `Layer.tsx` limits the near-black contrast floor to mobile, and task, company, channel, and attachment rows use medium-weight titles.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2992](https://github.com/macro-inc/macro/pull/2992): Earlier adjustment to the default light and dark palette values.
