---
pr: 5344
title: "fix(core): stop ParamsProvider triggering reactivity on all url params changes"
date: 2026-07-31
area: "core"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/ParamsProvider.test.tsx"
  - "apps/web/src/lib/core/component/ParamsProvider.tsx"
severity: user-facing
source: enriched
---

# fix(core): stop ParamsProvider triggering reactivity on all url params changes

[#5344](https://github.com/macro-inc/macro/pull/5344), merged 2026-07-31.

## Symptom

Changing any URL parameter reran consumers of unrelated parameters.

## Root cause

`ParamsProvider` exposed a single shallow-merged parameter accessor, so all consumers subscribed to changes in the object.

## Fix

Expose stable per-key accessors in `ParamsProvider.tsx`. Increment version counters for keys targeted by `goToLocationFromParams` so repeated imperative navigation can retrigger those consumers.

## How it was found

_not recorded_

## Prevention

`ParamsProvider.test.tsx` covers isolated parameter reactivity and repeated imperative navigation.

## Prior art

None found.
