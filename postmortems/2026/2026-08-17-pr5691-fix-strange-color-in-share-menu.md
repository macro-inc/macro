---
pr: 5691
title: "fix(colors): fix strange color in share menu"
date: 2026-08-17
area: "colors"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: enriched
---

# fix(colors): fix strange color in share menu

[#5691](https://github.com/macro-inc/macro/pull/5691), merged 2026-08-17.

## Symptom

Share menu and channel forwarding controls displayed unintended background colors.

## Root cause

The share panels in `ShareButton.tsx` and the forwarding control wrapper in `ForwardToChannel.tsx` lacked explicit background classes for their surfaces.

## Fix

`ShareButton.tsx` uses `bg-dialog` for the affected panels. `ForwardToChannel.tsx` applies `bg-surface` to the control wrapper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
