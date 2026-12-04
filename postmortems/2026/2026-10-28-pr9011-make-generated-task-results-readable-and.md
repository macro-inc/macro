---
pr: 9011
title: "fix(agent-views): make generated task results readable and responsive"
date: 2026-10-28
area: "agent-views"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/dynamic-ui/browser-test/index.html"
  - "apps/web/src/features/dynamic-ui/browser-test/main.tsx"
  - "apps/web/src/features/dynamic-ui/browser-test/playwright.config.ts"
  - "apps/web/src/features/dynamic-ui/browser-test/results.browser.e2e.ts"
  - "apps/web/src/features/dynamic-ui/browser-test/vite.config.ts"
  - "apps/web/src/features/dynamic-ui/core/Layout.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/List.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/TaskResultRow.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agent-views): make generated task results readable and responsive

[#9011](https://github.com/macro-inc/macro/pull/9011), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Agent-rendered task lists let status, priority, assignee and timestamps crowd out task titles in narrow splits and on phones.

MACRO-01a17935-30a4-7c0e-b0c1-db1c485d29f9

## Fix

- Give task titles a wrapping line above their live metadata and timestamp, including unbroken titles; retain the shared status icon, property editors, and split navigation.
- Stack horizontal result groups below 672px of container width, including nested columns and narrow splits on desktop.
- Cover desktop, narrow split and touch layouts with real collection cards, keyboard opening, taps, and 44px title targets; update the web and AI interaction guides.
- Build on open #8885/#8886: they replace the list widget, so this PR targets `synoet/present-view-cards` to keep its diff scoped to this fix. Mobile behavior is the same content in one column.


[Open the full app against hosted dev](https://wolf-macro-google:3088/app/) and sign in using a dev account email code.

[Open the live task-list fixture](https://wolf-macro-google:3188/) (sample data, no sign-in; trust `infra/local/certs/ca.pem` on the viewing machine). The viewer must resolve the hostname and reach the port.

Browser screenshots use private headless Chromium, the real collection-card shell, and deterministic sample metadata. Before isolates the base task-row layout with fixture-backed display slots; after uses the production task row. [Capture details](https://github.com/macro-inc/macro/blob/pr-assets/9011/README.md).

| Container | Before | After |
| --- | --- | --- |
| Desktop |  |  |
| Narrow split |  |  |
| Phone with touch |  |  |

Both Vite previews run in this worktree with polling to avoid the shared host file-watcher limit. Stop the app with `kill 2355509` and the fixture with `kill 1493762`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/dynamic-ui/browser-test/index.html`
- `apps/web/src/features/dynamic-ui/browser-test/main.tsx`
- `apps/web/src/features/dynamic-ui/browser-test/playwright.config.ts`
- `apps/web/src/features/dynamic-ui/browser-test/results.browser.e2e.ts`
- `apps/web/src/features/dynamic-ui/browser-test/vite.config.ts`

## Prior art

_not recorded_
