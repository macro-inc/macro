---
pr: 7141
title: "fix(ui): remove full round on core input component"
date: 2026-09-28
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Input.tsx"
  - "apps/web/src/components/ui/components/InputGroup.tsx"
  - "apps/web/src/lib/core/component/ItemPreview.tsx"
severity: user-facing
source: enriched
---

# fix(ui): remove full round on core input component

[#7141](https://github.com/macro-inc/macro/pull/7141), merged 2026-09-28.

## Symptom

Shared text inputs appeared pill-shaped.

## Root cause

`Input.tsx` and `InputGroup.tsx` used `rounded-full` in the base styles.

## Fix

Switch both input styles to `rounded-lg`. Update the related preview control in `ItemPreview.tsx` to use a lighter border and `rounded-md`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
