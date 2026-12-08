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
source: enriched
---

# fix(email): drop leftover-canvas CSS zoom

[#6374](https://github.com/macro-inc/macro/pull/6374), merged 2026-09-24.

## Symptom

Wide HTML email rendered with shrunken text and scaled-down layouts.

## Root cause

The email renderer still applied fit-to-width CSS zoom, and the web host did not constrain its width to the email pane.

## Fix

Remove zoom and the helper from `packages/email-renderer/src/`, and constrain the host in `features/email-message` so wide layouts scroll inside the pane. Preserve containment for wrapping content.

## How it was found

_not recorded_

## Prevention

Update wide-table fixtures and snapshots and add narrow-pane coverage in `packages/email-renderer/tests/rendering.pw.ts` and `email-message-body.test.ts`.

## Prior art

- [#5926](https://github.com/macro-inc/macro/pull/5926): Earlier attempt at removing the remaining zoom.
- [#5890](https://github.com/macro-inc/macro/pull/5890): Earlier email readability and sizing work on which that attempt was based.
