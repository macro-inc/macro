---
pr: 9025
title: "fix(icons): stop the agent sparkle from turning"
date: 2026-10-28
area: "icons"
crates:
  - "web"
paths:
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/icon-motion.test.ts"
  - "apps/web/src/components/icon/system/icon-motion.ts"
severity: user-facing
source: enriched
---

# fix(icons): stop the agent sparkle from turning

[#9025](https://github.com/macro-inc/macro/pull/9025), merged 2026-10-28.

## Symptom

The Agents navigation icon rotated on hover and press, making it look like it shook.

## Root cause

`icon-motion.ts` included `sparkle` in both hover eligibility and the rotation case.

## Fix

`apps/web/src/components/icon/system/icon-motion.ts` removes sparkle from both cases. Pressing it retains the shared scale animation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/icon/system/icon-motion.test.ts` checks that hover does not animate the sparkle and press applies no rotation.

## Prior art

None found.
