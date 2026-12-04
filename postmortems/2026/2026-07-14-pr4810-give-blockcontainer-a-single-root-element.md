---
pr: 4810
title: "fix(call): give BlockContainer a single root element"
date: 2026-07-14
area: "call"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-call/component/CallBlockAdapter.tsx"
severity: user-facing
source: backfilled
---

# fix(call): give BlockContainer a single root element

[#4810](https://github.com/macro-inc/macro/pull/4810), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Option A change (#4790) wrapped the call block in DocumentBlockContainer, whose BlockContainer requires its children to resolve to a single HTMLElement — but ModalsProvider renders sibling overlays, so the block rendered nothing and logged "BlockContainer must be used with a single HTMLElement". Nest ModalsProvider inside the root div (its drawer/modal portal out of flow) so the container sees one element.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
