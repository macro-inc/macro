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
source: enriched
---

# fix(call): give BlockContainer a single root element

[#4810](https://github.com/macro-inc/macro/pull/4810), merged 2026-07-14.

## Symptom

The call block rendered nothing and logged that `BlockContainer` required a single HTMLElement.

## Root cause

`CallBlockAdapter.tsx` put `ModalsProvider` above the root element. Its sibling overlays made the children of the block container resolve to multiple elements.

## Fix

`CallBlockAdapter` puts the provider inside the root div. The container receives one element, while the drawer and modal still render through portals.

## How it was found

The runtime log reported the single-element requirement.

## Prevention

No new regression test added.

## Prior art

- [#4790](https://github.com/macro-inc/macro/pull/4790): The earlier call access-badge change introduced the block container wrapper.
