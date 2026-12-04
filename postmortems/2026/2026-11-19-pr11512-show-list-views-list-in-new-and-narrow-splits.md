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
source: enriched
---

# fix(view-shell): show list views' list in new and narrow splits

[#11512](https://github.com/macro-inc/macro/pull/11512), merged 2026-11-19.

## Symptom

A secondary Notifications split could show an empty preview behind Show navigation. Narrow desktop Chat could likewise show a conversation placeholder instead of its list.

## Root cause

Secondary splits initialized with navigation collapsed, and the Chat shell no longer declared its aside as a list.

## Fix

`SplitPanel.tsx` starts secondary navigation open. `ViewShell` and Chat use the list-aside behavior so narrow splits give the collection list the full width.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/browser-test/list-split.browser.e2e.ts` checks a secondary list split across the 720 px breakpoint.

## Prior art

None found.
