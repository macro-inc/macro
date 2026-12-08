---
pr: 12620
title: "fix(search): run phone Search on the keyboard's Search key"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/mobile/MobileSearchInput.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchInput.tsx"
  - "apps/web/src/features/universal-input/browser-test/feature-flags-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/global-search-service-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): run phone Search on the keyboard's Search key

[#12620](https://github.com/macro-inc/macro/pull/12620), merged 2026-12-01.

## Symptom

Pressing Return on phone Search inserted a newline instead of running a full-text
search.

## Root cause

The universal input converted the field into a textarea with the Enter hint and removed
its search submission behavior.

## Fix

`apps/web/src/features/command/mobile/MobileSearchInput.tsx` uses the Search hint and
handles line-break input as search submission when the field is in search mode. It ends
an unfinished operator and dismisses the keyboard, while the Universal Input composer
still accepts newlines.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/mobile/MobileSearchInput.test.tsx` covers full-text
submission and unfinished operators.
`apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts` updates
phone search coverage.

## Prior art

None found.
