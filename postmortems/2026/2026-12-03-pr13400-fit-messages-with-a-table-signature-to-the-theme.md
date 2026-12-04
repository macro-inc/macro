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
source: backfilled
---

# fix(email): fit messages with a table signature to the theme

[#13400](https://github.com/macro-inc/macro/pull/13400), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

MACRO-7453. When an email comes from a sender who isn't personal and contains a table outside a signature, the reader shows it "as designed" on a white panel (`adaptColors = isPersonal || !body.hasTable`). Only Gmail (`.gmail_signature`) and Macro (`.macro-email-signature`) signatures were recognized. So a reply signed with a table from Outlook, Apple Mail, Thunderbird or a signature generator showed the whole message, body included, as a bright white box with black text in dark and tinted themes. Outlook inboxes saw this most, because their messages are never personal.

## Fix

One rule in `core/signature.ts` decides whether a table lays out the email. It runs on parse5 nodes (the reader's `hasTable`) and on the DOM (`hasLayoutTable`, which the compose quote and `HtmlRender` use) through a small `HtmlTree` adapter.

```
walk the body in document order
  signature marker (class/id, incl. Outlook's x_ quoted copies) -> skip subtree
  visible text after a candidate table                          -> layout
  table:
    no visible text before it | in a quoted message |
    a page width on it or inside it | > 800 chars of text |
    a style rule sizing anything >= 480px                       -> layout
    otherwise                                                   -> candidate (trailing signature)
no layout table found -> adapt to the theme
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/email-renderer/src/core/html.test.ts`
- `packages/email-renderer/tests/rendering.pw.ts`

## Prior art

_not recorded_
