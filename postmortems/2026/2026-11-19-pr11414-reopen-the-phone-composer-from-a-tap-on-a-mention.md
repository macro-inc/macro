---
pr: 11414
title: "fix(channels): reopen the phone composer from a tap on a mention"
date: 2026-11-19
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/CollapsedInput.tsx"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/browser-test/long-mention.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(channels): reopen the phone composer from a tap on a mention

[#11414](https://github.com/macro-inc/macro/pull/11414), merged 2026-11-19.

## Symptom

Tapping a long document or task mention in the collapsed phone channel composer did not reopen it.

## Root cause

Mention chips reenabled pointer events inside the disabled preview wrapper and stopped the tap from reaching its button.

## Fix

`CollapsedInput` disables pointer events on all preview descendants with sufficient priority to override the chip styles. The preview button receives the gesture and focuses the editor.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Input/browser-test/long-mention.browser.e2e.ts` adds a phone regression for reopening the composer.

## Prior art

None found.
