---
pr: 11961
title: "fix(properties): keep a link's remove button off its text"
date: 2026-11-24
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/features/property/editors/inline/browser-test/inline-focus.browser.e2e.ts"
  - "apps/web/src/features/property/editors/inline/browser-test/inline-focus.tsx"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
severity: user-facing
source: enriched
---

# fix(properties): keep a link's remove button off its text

[#11961](https://github.com/macro-inc/macro/pull/11961), merged 2026-11-24.

## Symptom

The Link property remove button overlapped the title, which could show through the fade in dark mode.

## Root cause

The inline editor positioned the remove action over the end of the title with a translucent hover background.

## Fix

In `InlineLinkEditor.tsx`, the button takes its own space after the title, which truncates first. It appears on desktop hover or focus and stays available on touch.

## How it was found

_not recorded_

## Prevention

`property/editors/inline/browser-test/inline-focus.browser.e2e.ts` covers focus and separate space for the remove action.

## Prior art

None found.
