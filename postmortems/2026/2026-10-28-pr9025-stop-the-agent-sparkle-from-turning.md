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
source: backfilled
---

# fix(icons): stop the agent sparkle from turning

[#9025](https://github.com/macro-inc/macro/pull/9025), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The shared icon motion singled out the sparkle glyph: it was the only navigation rail icon with hover motion, and it rotated 8° on hover and 15° on press. The Agents icon in the outer rail looked like it was shaking.

## Fix

- `icon-motion.ts`: remove `sparkle` from the hover glyphs and from the rotating glyphs. It keeps the shared press-and-settle scale that the other rail icons use.
- Add a test, and update the icon system README's hover rule.
- Earlier commits on this branch, which changed the composer greeting and added an Agents-only opt-out in the rail, are reverted; the net diff is the shared motion change only.


<div><a href="https://cursor.com/agents/bc-48704b2f-fcd4-47ce-93ad-852cbd57cad4?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-48704b2f-fcd4-47ce-93ad-852cbd57cad4&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/icon/system/icon-motion.test.ts`

## Prior art

_not recorded_
