---
pr: 13307
title: "fix(home): press a focused button on Enter instead of jumping to the chat box"
date: 2026-12-03
area: "home"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts"
  - "apps/web/src/components/list/browser-test/list-enter.tsx"
  - "apps/web/src/features/home/home-agent-composer.tsx"
  - "apps/web/src/features/home/home-composer-enter.ts"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(home): press a focused button on Enter instead of jumping to the chat box

[#13307](https://github.com/macro-inc/macro/pull/13307), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On Home's start screen, Enter on a focused button (Filter Home, Search Home, the tutorial and its Dismiss) moved focus into the chat box instead of pressing it, because Home's split-wide Enter key for the composer took the key first. That key now leaves a focused button or link to answer Enter itself, as the list beside it has since #13258, and Enter elsewhere on the screen still moves into the chat box. The key's registration moves to its own module so the list Enter browser suite runs it on a start-screen pane, and the new button and tutorial cases there fail without the fix. The composer's own buttons follow the same rule, so Enter on a focused Send sends instead of moving back into the input.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts`
- `apps/web/src/components/list/browser-test/list-enter.tsx`

## Prior art

_not recorded_
