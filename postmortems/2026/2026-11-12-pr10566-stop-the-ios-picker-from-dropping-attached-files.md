---
pr: 10566
title: "fix(email-compose): stop the iOS picker from dropping attached files"
date: 2026-11-12
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/directive/fileSelector.test.ts"
  - "apps/web/src/lib/core/directive/fileSelector.ts"
severity: user-facing
source: enriched
---

# fix(email-compose): stop the iOS picker from dropping attached files

[#10566](https://github.com/macro-inc/macro/pull/10566), merged 2026-11-12.

## Symptom

Choosing a photo or file in the iOS email composer could return to compose without
attaching anything or showing an error.

## Root cause

 `fileSelector` opened the native picker on a detached file input. WebKit could collect
it before the picker returned and discard its change event.

## Fix

`apps/web/src/lib/core/directive/fileSelector.ts` keeps the input in the document until
the picker responds. It removes it after selection or cancellation and stops the
synthetic click from bubbling.

## How it was found

Garbage collection and allocation churn reproduced the dropped picker result in the iOS
Simulator's native WKWebView.

## Prevention

`apps/web/src/lib/core/directive/fileSelector.test.ts` checks that the picker input
stays attached until it answers.

## Prior art

- [#9270](https://github.com/macro-inc/macro/pull/9270): Removes the previous reference that had kept the picker input alive.
