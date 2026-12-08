---
pr: 8924
title: "fix(block-md): match Copy as prompt island to header actions"
date: 2026-10-27
area: "block-md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DispatchAgentMenu.tsx"
severity: user-facing
source: enriched
---

# fix(block-md): match Copy as prompt island to header actions

[#8924](https://github.com/macro-inc/macro/pull/8924), merged 2026-10-27.

## Symptom

The Copy as prompt action looked heavier than the neighboring task header buttons.

## Root cause

In `DispatchAgentMenu.tsx`, `DispatchAgentButton` specified a deeper layer and used outline segments.

## Fix

Remove the explicit depth and use ghost segments. Both labeled and icon-only header actions get the matching frame.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
