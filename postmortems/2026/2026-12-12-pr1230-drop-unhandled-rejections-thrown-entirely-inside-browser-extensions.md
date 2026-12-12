---
pr: 1230
title: "fix(web): drop unhandled rejections thrown entirely inside browser extensions"
date: 2026-12-12
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/ignorableErrors.ts"
  - "apps/web/src/observability/browser.ts"
  - "apps/web/src/observability/browser.test.ts"
severity: internal
source: written
---

# fix(web): drop unhandled rejections thrown entirely inside browser extensions

[#1230](https://github.com/macro-inc/macro-internal/pull/1230).

## Symptom

Web-app error logs held about 81k extension errors a week (roughly 29% of
them), led by "Cannot read properties of undefined (reading 'M_ID')", all
with `error.source=unhandledrejection` and a stack inside a
`chrome-extension://` script.

## Root cause

The window `error` handler dropped extension noise with `isIgnorableError`,
but the `unhandledrejection` handler reported every rejection. A rejection
has no `filename`, so the source URL check alone could not catch it.

## Fix

`isIgnorableError` also takes a stack and ignores an error whose script URLs
are all extension URLs. The rejection handler applies it to `Error` reasons.

## How it was found

Production web-app error logs, grouped by message and `error.source`.

## Prevention

A test in `browser.test.ts` fires an all-extension rejection, an app
rejection that passes through an extension, and a non-Error rejection. A new
global error listener applies `isIgnorableError`.

## Prior art

[#8213](2026-10-19-pr8213-symbolicate-web-and-native-errors-and-drop.md)
added `isIgnorableError` for window errors and PostHog exceptions but left
the rejection handler unfiltered.
