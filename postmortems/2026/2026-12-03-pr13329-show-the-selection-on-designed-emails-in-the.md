---
pr: 13329
title: "fix(email): show the selection on designed emails in the reading pane"
date: 2026-12-03
area: "email"
crates:
  - "email-renderer"
paths:
  - "packages/email-renderer/README.md"
  - "packages/email-renderer/src/browser/renderer.ts"
  - "packages/email-renderer/tests/rendering.pw.ts"
severity: user-facing
source: enriched
---

# fix(email): show the selection on designed emails in the reading pane

[#13329](https://github.com/macro-inc/macro/pull/13329), merged 2026-12-03.

## Symptom

Selected text in a designed email could look unselected against its white panel or a
dark section in the email.

## Root cause

The renderer inherited the host page's theme-dependent selection tint, which could have
little contrast against the email's own colors.

## Fix

`packages/email-renderer/src/browser/renderer.ts` uses system highlight and highlight
text colors for the designed email panel. Theme-adapted bodies keep the host tint.

## How it was found

_not recorded_

## Prevention

`packages/email-renderer/tests/rendering.pw.ts` checks selection colors on the designed
email panel.

## Prior art

- [#11511](https://github.com/macro-inc/macro/pull/11511): Also controls theme and contrast for designed email bodies.
