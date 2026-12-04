---
pr: 6597
title: "fix(home): fix ai input padding"
date: 2026-09-18
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
severity: user-facing
source: enriched
---

# fix(home): fix ai input padding

[#6597](https://github.com/macro-inc/macro/pull/6597), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Update the outer composer and inner editor padding in `ChatComposer.tsx`. The outer frame uses uniform padding and the scrolling editor has its own horizontal inset.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
