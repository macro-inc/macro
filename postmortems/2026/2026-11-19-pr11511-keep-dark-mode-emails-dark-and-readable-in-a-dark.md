---
pr: 11511
title: "fix(email): keep dark-mode emails dark and readable in a dark theme"
date: 2026-11-19
area: "email"
crates:
  - "email-renderer"
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/HtmlRender.tsx"
  - "apps/web/src/lib/core/email/index.ts"
  - "packages/email-renderer/README.md"
  - "packages/email-renderer/src/browser/color-scheme.ts"
  - "packages/email-renderer/src/browser/colors.adversarial.test.ts"
  - "packages/email-renderer/src/browser/colors.ts"
  - "packages/email-renderer/src/browser/index.ts"
  - "packages/email-renderer/src/browser/renderer.ts"
  - "packages/email-renderer/src/core/css.test.ts"
  - "packages/email-renderer/src/core/css.ts"
  - "packages/email-renderer/src/core/html.test.ts"
  - "packages/email-renderer/src/core/html.ts"
  - "packages/email-renderer/src/core/index.ts"
  - "packages/email-renderer/src/core/signature.ts"
  - "packages/email-renderer/tests/rendering.pw.ts"
  - "packages/email-renderer/tests/snapshots/google-calendar-invite-dark-600.png"
severity: user-facing
source: enriched
---

# fix(email): keep dark-mode emails dark and readable in a dark theme

[#11511](https://github.com/macro-inc/macro/pull/11511), merged 2026-11-19.

## Symptom

Some dark-mode emails still had light backgrounds or unreadable text.

## Root cause

The renderer did not adapt light gradients, treated signature-only tables as designed layouts, and evaluated sender color-scheme rules independently of the app theme.

## Fix

Apply sender color-scheme CSS using the active app theme and adapt light gradients while preserving contrast on painted backgrounds. Use `hasLayoutTable` to ignore signature tables in the reader and composer quote.

## How it was found

_not recorded_

## Prevention

Add renderer cases in `packages/email-renderer/tests/rendering.pw.ts` and `src/core/html.test.ts`, and quote coverage in `prepare-email-body.test.ts`.

## Prior art

None found.
