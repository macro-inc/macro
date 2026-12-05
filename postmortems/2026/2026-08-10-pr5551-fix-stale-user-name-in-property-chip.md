---
pr: 5551
title: "fix(md): fix stale user name in property chip"
date: 2026-08-10
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/extractors/PropertyText.tsx"
severity: user-facing
source: enriched
---

# fix(md): fix stale user name in property chip

[#5551](https://github.com/macro-inc/macro/pull/5551), merged 2026-08-10.

## Symptom

Changing the selected user could leave a property chip displaying the previous user's name.

## Root cause

`PropertyText.tsx` used a non-keyed conditional, reusing the user display instance after its ID changed.

## Fix

Key the conditional on the ID and pass the concrete ID to the chip. A new ID then mounts a fresh user display.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5471](https://github.com/macro-inc/macro/pull/5471): Addressed stale display names in other UI call sites.
