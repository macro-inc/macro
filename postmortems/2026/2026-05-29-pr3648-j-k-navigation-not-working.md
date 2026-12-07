---
pr: 3648
title: "fix(projects): j/k navigation not working"
date: 2026-05-29
area: "projects"
crates: []
paths:
  - "js/app/packages/block-project/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(projects): j/k navigation not working

[#3648](https://github.com/macro-inc/macro/pull/3648), merged 2026-05-29.

## Symptom

The J and K navigation shortcuts did not work in the project view.

## Root cause

`block-project/component/Block.tsx` attached a second hotkey scope to an element already scoped by the block system.

## Fix

Remove the custom scope attachment and pass `blockHotkeyScopeSignal.get()` to the project content. Its navigation handlers use the scope the block container already registered.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
