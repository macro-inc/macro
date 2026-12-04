---
pr: 3738
title: "fix(icon): render entity icons with explicit size class for Safari"
date: 2026-06-03
area: "icon"
crates: []
paths:
  - "js/app/packages/core/component/EntityIcon.tsx"
severity: user-facing
source: enriched
---

# fix(icon): render entity icons with explicit size class for Safari

[#3738](https://github.com/macro-inc/macro/pull/3738), merged 2026-06-03.

## Symptom

Most entity icons were invisible in Safari. The AI icon still rendered.

## Root cause

`EntityIcon` and `CustomEntityIcon` relied on percentage dimensions in the SVG attributes, which Safari did not resolve for these flex items.

## Fix

`EntityIcon.tsx` passes `size-full` to the SVG in both renderers. The icons receive dimensions from CSS inside their existing wrappers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
