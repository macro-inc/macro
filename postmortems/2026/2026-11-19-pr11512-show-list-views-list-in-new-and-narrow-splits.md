---
pr: 11512
title: "fix(view-shell): show list views' list in new and narrow splits"
date: 2026-11-19
area: "view-shell"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/tests/SplitPanel-collection-navigation.test.tsx"
  - "apps/web/src/components/view-shell/README.md"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/browser-test/list-split.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/list-split.html"
  - "apps/web/src/components/view-shell/browser-test/list-split.tsx"
  - "apps/web/src/components/view-shell/view-shell-context.ts"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/channels-view.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(view-shell): show list views' list in new and narrow splits

[#11512](https://github.com/macro-inc/macro/pull/11512), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A split opened beside another started with its workspace navigation hidden at
any width, while list views (Notifications) only fill a split with their list
at 720px or narrower. A new Notifications split wider than 720px therefore
showed an empty preview behind a **Show navigation** toggle. Desktop Chat had
the same symptom at 720px or narrower: a layout rework dropped its `asideList`,
so a narrow split showed "Select a conversation" behind the overlay toggle.

The width breakpoint itself was already shared (ViewShell measures its own
root against 720px); the disagreement came from the new-split default.

Task: https://macro.com/app/task/01a1f4d6-6be0-7058-9db8-08fd17f70c0e

## Fix

Only the 720px breakpoint hides navigation automatically now:

```
split width   nothing open                  row open
> 720px       list docked beside preview    list + preview (user may hide)
<= 720px      list fills the split          preview fills it, Back -> list
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/SplitPanel-collection-navigation.test.tsx`
- `apps/web/src/components/view-shell/ViewShell.test.tsx`
- `apps/web/src/components/view-shell/browser-test/list-split.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/list-split.html`
- `apps/web/src/components/view-shell/browser-test/list-split.tsx`
- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`

## Prior art

_not recorded_
