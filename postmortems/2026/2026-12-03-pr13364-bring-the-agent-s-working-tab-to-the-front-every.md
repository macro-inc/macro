---
pr: 13364
title: "fix(teammate): bring the agent's working tab to the front every step"
date: 2026-12-03
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/browser/DESIGN.md"
  - "packages/teammate/behavior/capabilities/browser/session.ts"
  - "packages/teammate/behavior/capabilities/browser/test/chromium.test.ts"
severity: user-facing
source: enriched
---

# fix(teammate): bring the agent's working tab to the front every step

[#13364](https://github.com/macro-inc/macro/pull/13364), merged 2026-12-03.

## Symptom

An agent's live screen could show the foreground tab while the agent worked in a different tab behind it.

## Root cause

The browser session used its selected page without activating that page in Chrome before each step or attachment.

## Fix

`browser/session.ts` calls `live.page.bringToFront()` in `inTurn`. The page the session is using becomes visible before browser work begins.

## How it was found

A development session reported working on one page while its live screen still showed the first tab.

## Prevention

`packages/teammate/behavior/capabilities/browser/test/chromium.test.ts` foregrounds a different tab, runs a browser step, and verifies the active tab is the session's page.

## Prior art

None found.
