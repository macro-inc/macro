---
pr: 13146
title: "fix(agents): stop the touch model card returning after its sheet closes"
date: 2026-12-02
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/AGENTS.md"
  - "apps/web/src/features/agents-view/browser-test/model-selector.touch.browser.e2e.ts"
  - "apps/web/src/features/agents-view/browser-test/new-conversation.tsx"
  - "apps/web/src/features/agents-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/agents-view/views/mobile/model-selector.tsx"
severity: user-facing
source: enriched
---

# fix(agents): stop the touch model card returning after its sheet closes

[#13146](https://github.com/macro-inc/macro/pull/13146), merged 2026-12-02.

## Symptom

Closing the touch model sheet could bring back a closed card that remained visible, took focus, and ignored outside taps.

## Root cause

Removing the card while closing the popover left the library's animation presence in a hiding state. The detached node could not emit the event needed to finish hiding.

## Fix

Use `forceMount` in `views/mobile/model-selector.tsx` and mount the card portal only while `cardOpen()` is true. The app now owns when the card exists.

## How it was found

Real touch interactions reproduced the stale card in iOS browser simulators and Chromium.

## Prevention

`apps/web/src/features/agents-view/browser-test/model-selector.touch.browser.e2e.ts` covers phone and tablet dismissal and selection paths.

## Prior art

- [#12189](https://github.com/macro-inc/macro/pull/12189): It changed the same selector's focus and state restoration.
