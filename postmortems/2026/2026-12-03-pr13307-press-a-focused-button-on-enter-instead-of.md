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
source: enriched
---

# fix(home): press a focused button on Enter instead of jumping to the chat box

[#13307](https://github.com/macro-inc/macro/pull/13307), merged 2026-12-03.

## Symptom

Pressing Enter on a focused Home start-screen button could focus the composer instead of activating the button.

## Root cause

The split-wide Enter shortcut ran before the focused control received its normal action.

## Fix

Home's composer shortcut yields when a focused button or link owns Enter. With no such control focused, Enter still moves to the composer.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts` covers focused Home and composer controls.

## Prior art

- [#13258](https://github.com/macro-inc/macro/pull/13258): Applied the same Enter ownership rule to the adjacent list.
