---
pr: 6374
title: "fix(email): drop leftover-canvas CSS zoom"
date: 2026-09-24
area: "email"
crates:
  - "email-renderer"
  - "web"
paths:
  - "apps/web/src/features/email-message/primitives/email-message-body.test.ts"
  - "apps/web/src/features/email-message/primitives/email-message-body.ts"
  - "apps/web/src/features/email-message/views/email-message-body.tsx"
  - "packages/email-renderer/README.md"
  - "packages/email-renderer/src/browser/email-body-containment-css.ts"
  - "packages/email-renderer/src/browser/renderer.ts"
  - "packages/email-renderer/src/core/fit-to-width-zoom.test.ts"
  - "packages/email-renderer/src/core/fit-to-width-zoom.ts"
  - "packages/email-renderer/tests/fixtures/wide-table.json"
  - "packages/email-renderer/tests/rendering.pw.ts"
  - "packages/email-renderer/tests/snapshots/wide-table-dark-360.png"
  - "packages/email-renderer/tests/snapshots/wide-table-dark-800.png"
  - "packages/email-renderer/tests/snapshots/wide-table-light-360.png"
  - "packages/email-renderer/tests/snapshots/wide-table-light-800.png"
severity: user-facing
source: backfilled
---

# fix(email): drop leftover-canvas CSS zoom

[#6374](https://github.com/macro-inc/macro/pull/6374), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

PR #5926 could not run Macro's credentialed pipelines because its head branch lived on a personal fork. It also stacked on #5890, which has since merged.

The remaining behavior change is still useful: leftover CSS `zoom` shrinks wide designed email and its text. Constrained content should wrap, while genuinely wide layouts should remain at native size and scroll horizontally.

## Fix

- Removes the renderer's leftover fit-to-width zoom and its obsolete helper.
- Keeps image, signature, quote, and code containment intact.
- Constrains the app host to the email pane so wide layouts scroll inside the message.
- Updates the wide-table fixtures, Linux snapshots, regression coverage, and supporting research.

This replaces #5926 with a `macro-inc/macro` head branch and applies the intended change to the current email-renderer architecture.

## How it was found

_not recorded_

## Prevention

- [x] `just check`
- [x] Email renderer Node suite: 60 tests passed
- [x] Email renderer behavioral Chromium suite: 16 tests passed
- [x] Wide-table Linux snapshots: light and dark at 360px and 800px
- [x] Narrow-pane regression: prose, `<pre>`, signatures, and quotes stay within 240px at native `zoom: 1`
- [x] GitHub review fixture at 360px: native `zoom: 1`, wrapped `<pre>`, and no horizontal overflow
- [x] Focused app regression test: 3 tests passed
- [x] Email renderer type-check and lint

## Prior art

_not recorded_
