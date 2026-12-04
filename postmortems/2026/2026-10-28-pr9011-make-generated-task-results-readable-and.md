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
source: enriched
---

# fix(agent-views): make generated task results readable and responsive

[#9011](https://github.com/macro-inc/macro/pull/9011), merged 2026-10-28.

## Symptom

Generated task lists crowded out titles in narrow splits and on phones.

## Root cause

Inline status, priority, owner, and timestamp metadata competed with the task title for row width.

## Fix

Give titles a wrapping line above their live metadata and timestamps. Stack horizontal groups in containers narrower than 672 pixels.

## How it was found

_not recorded_

## Prevention

The PR body describes browser fixture coverage for desktop, narrow, and touch layouts, including keyboard and tap targets.

## Prior art

None found.
