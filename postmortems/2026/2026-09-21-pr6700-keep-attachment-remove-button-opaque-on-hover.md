---
pr: 6700
title: "fix(channel): keep attachment remove button opaque on hover"
date: 2026-09-21
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/Attachments.tsx"
  - "apps/web/src/features/notifications/vitest.config.ts"
  - "apps/web/src/lib/core/vitest.config.ts"
  - "apps/web/src/lib/queries/vitest.config.ts"
severity: user-facing
source: enriched
---

# fix(channel): keep attachment remove button opaque on hover

[#6700](https://github.com/macro-inc/macro/pull/6700), merged 2026-09-21.

## Symptom

Hovering the remove button over a channel attachment made the thumbnail show through it. Web tests also failed to start in a restricted sandbox.

## Root cause

In `Attachments.tsx`, `hover:bg-hover` replaced the button's opaque fill with a translucent tint. Three Vitest configs also resolved the alias scan root above the workspace.

## Fix

Use hover and press overlays to keep the button's base fill. Remove the custom path scan root from the notifications, core, and query Vitest configs.

## How it was found

The hover issue was reported and confirmed by comparing computed styles. The sandbox test startup failed while scanning a restricted process directory.

## Prevention

Restore workspace-root discovery in the three affected `vitest.config.ts` files.

## Prior art

None found.
