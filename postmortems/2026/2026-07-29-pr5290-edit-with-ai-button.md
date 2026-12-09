---
pr: 5290
title: "fix: edit with ai button"
date: 2026-07-29
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DocumentAiEditBar.tsx"
  - "apps/web/src/features/channel/Message/tests/reactions.test.tsx"
severity: user-facing
source: enriched
---

# fix: edit with ai button

[#5290](https://github.com/macro-inc/macro/pull/5290), merged 2026-07-29.

## Symptom

The Edit with AI prompt could open without input focus or reopen with stale input.

## Root cause

`DocumentAiEditBar` reused its editor instance and opened the prompt by setting the expanded flag alone.

## Fix

`DocumentAiEditBar.tsx` clears the prompt on collapse and creates a configured editor when expanding. It focuses the new editor on the next animation frame and stops the button click from bubbling.

## How it was found

_not recorded_

## Prevention

`channel/Message/tests/reactions.test.tsx` changes its existing test setup to skip hover.

## Prior art

- [#5186](https://github.com/macro-inc/macro/pull/5186): Adjusted dismissal of the same editing prompt.
