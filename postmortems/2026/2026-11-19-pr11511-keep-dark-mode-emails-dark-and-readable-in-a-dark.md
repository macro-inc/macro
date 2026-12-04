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
source: backfilled
---

# fix(email): keep dark-mode emails dark and readable in a dark theme

[#11511](https://github.com/macro-inc/macro/pull/11511), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

In dark mode some emails still render with a light background. Three causes are fixed here:

- Color adaptation removed light background colors but not light gradients, and recolored text that sits on a background image or gradient, which could make it unreadable.
- Any `<table>` makes a non-personal email a "designed" email shown on a white panel. A signature laid out as a table counted too, even when the signature is collapsed and hidden.
- Senders that ship their own dark mode (`@media (prefers-color-scheme: dark)` rules) were ignored: their rules followed the operating system rather than the app theme, and the white panel replaced their dark design.

The designed-email decision itself (any table outside the signature, plus the personal-sender rule) is unchanged.

Task: https://macro.com/app/task/01a1f4dd-11af-72d8-8714-2866ac1da2e2

## Fix

```
mount (reader) / HtmlRender (composer quote)
  └─ applySenderColorScheme(root, theme, adaptColors)
       light theme ─────────────► apply light rules ─► adaptColors ? adapt : white panel
       dark theme ─► apply dark rules
                       ├─ they paint a color/gradient ─► adapt (sender's dark design, contrast-checked)
                       └─ they don't ─► adaptColors ? adapt (dark rules on)
                                                    : white panel (light rules on)
```

`applyColorScheme` evaluates each `prefers-color-scheme` media query against the app's scheme: a query for the other scheme is dropped, a matching condition is replaced with an always-true one, and queries it can't evaluate (`not`, unparsed preludes) are dropped.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts`
- `packages/email-renderer/src/browser/colors.adversarial.test.ts`
- `packages/email-renderer/src/core/css.test.ts`
- `packages/email-renderer/src/core/html.test.ts`
- `packages/email-renderer/tests/rendering.pw.ts`
- `packages/email-renderer/tests/snapshots/google-calendar-invite-dark-600.png`

## Prior art

_not recorded_
