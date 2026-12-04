---
pr: 13400
title: "fix(email): fit messages with a table signature to the theme"
date: 2026-12-03
area: "email"
crates:
  - "email-renderer"
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "packages/email-renderer/README.md"
  - "packages/email-renderer/src/browser/color-scheme.ts"
  - "packages/email-renderer/src/core/html.test.ts"
  - "packages/email-renderer/src/core/html.ts"
  - "packages/email-renderer/src/core/signature.ts"
  - "packages/email-renderer/tests/rendering.pw.ts"
  - "packages/email-renderer/viewer/main.ts"
severity: user-facing
source: enriched
---

# fix(email): fit messages with a table signature to the theme

[#13400](https://github.com/macro-inc/macro/pull/13400), merged 2026-12-03.

## Symptom

An email with a table-based signature could render on a white design panel in dark mode, even when the message body used ordinary text.

## Root cause

Layout detection recognized only two signature marker families. It counted tables in other signatures as email layout.

## Fix

Share table classification between the parse5 reader and DOM paths in `packages/email-renderer/src/core/signature.ts`. Recognize additional client signature markers and classify narrow trailing tables as signatures when the rest of the message and its styles support that classification.

## How it was found

_not recorded_

## Prevention

Add client marker and designed-email cases in `packages/email-renderer/src/core/html.test.ts` and browser agreement checks in `rendering.pw.ts`.

## Prior art

- [#11511](https://github.com/macro-inc/macro/pull/11511): Earlier email reader change to keep designed messages readable in dark mode.
