---
pr: 1201
title: "fix(share): read the block's permissions from Share's hover, focus and change handlers"
date: 2026-12-12
area: "share"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
severity: user-facing
source: written
---

# fix(share): read the block's permissions from Share's hover, focus and change handlers

[#1201](https://github.com/macro-inc/macro-internal/pull/1201).

## Symptom

Production error logs showed a `TypeError` reading `latest` or `refetch` of `undefined` when a block's Share button gained hover or focus, and after a sharing change inside a block.

## Root cause

`permissionsBlockResource` is a module-level block resource whose proxy finds its entry through the block context, which only exists under the block's owner. `warmShareDialog` (bound to `onPointerEnter`/`onFocusIn`) and `ShareModal`'s `refetch` (run after an `await` or from a change handler) read `permissionsBlockResource[0]` / `[1]` there, got `undefined`, and threw.

## Fix

`ShareModal` and `ShareTrigger` destructure the resource once in their setup, only inside a block, and every read uses that copy.

## How it was found

Production error logs, then code reading.

## Prevention

The test mock of `createBlockResource` now resolves only under a Solid owner, like the real one, and two tests drive the hover/focus warmup and a team access change from plain events.

## Prior art

- [#661](https://github.com/macro-inc/macro-internal/pull/661): a click handler with no owner read reactive state; same lesson, read owner-bound state during setup.
- [#8570](https://github.com/macro-inc/macro/pull/8570): element-connection callback ran outside its Solid owner.
