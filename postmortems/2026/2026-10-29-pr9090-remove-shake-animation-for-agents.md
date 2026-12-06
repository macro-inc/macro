---
pr: 9090
title: "fix(sidebar): remove shake animation for agents"
date: 2026-10-29
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/icon-motion.test.ts"
  - "apps/web/src/components/icon/system/icon-motion.ts"
severity: user-facing
source: enriched
---

# fix(sidebar): remove shake animation for agents

[#9090](https://github.com/macro-inc/macro/pull/9090), merged 2026-10-29.

## Symptom

The Agents sidebar sparkle still moved on press after its rotation was removed.

## Root cause

`actionIcon` in `icon-motion.ts` continued selecting sparkle glyphs for press and settle animation.

## Fix

`icon-motion.ts` excludes `sparkle` and its variants from interaction motion. The sidebar sparkle stays still on hover and press.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/icon/system/icon-motion.test.ts` checks that the default and filled sparkle do not animate.

## Prior art

- [#9025](https://github.com/macro-inc/macro/pull/9025): Removed rotation while leaving the press animation.
