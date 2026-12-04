---
pr: 12780
title: "fix(universal-input): pass its browser suite: the chooser inside Command K, results paging, current UI"
date: 2026-12-01
area: "universal-input"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/views/model-selector/desktop-model-selector.tsx"
  - "apps/web/src/features/command/views/command-results.tsx"
  - "apps/web/src/features/universal-input/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(universal-input): pass its browser suite: the chooser inside Command K, results paging, current UI

[#12780](https://github.com/macro-inc/macro/pull/12780), merged 2026-12-01.

## Symptom

Screen readers could miss the agent and model chooser inside Command K. Result pagination could also stop before the list became scrollable.

## Root cause

The body-level chooser portal sat outside the modal's accessible tree, and the pagination check read a stale virtualizer viewport measurement.

## Fix

Mount the chooser inside the command dialog and recheck pagination after viewport growth. Update browser expectations for intended UI changes.

## How it was found

The universal input browser suite had eight failures, including these two defects.

## Prevention

Updated the suite under `features/universal-input/browser-test/` for chooser access and paging.

## Prior art

None found.
