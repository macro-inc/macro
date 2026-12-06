---
pr: 3358
title: "fix(soup): fix key properties for non task view"
date: 2026-05-19
area: "soup"
crates: []
paths:
  - "js/app/packages/entity/src/extractors-property/entity-key-properties.tsx"
severity: user-facing
source: enriched
---

# fix(soup): fix key properties for non task view

[#3358](https://github.com/macro-inc/macro/pull/3358), merged 2026-05-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`entity-key-properties.tsx` updates rendering to use the shared `Property` component. It checks whether values are present and distinguishes user entity properties when rendering key properties.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
