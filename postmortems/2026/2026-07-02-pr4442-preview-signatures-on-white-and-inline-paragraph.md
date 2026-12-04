---
pr: 4442
title: "fix(email): preview signatures on white and inline paragraph margins"
date: 2026-07-02
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/settings/SignatureEditor.css"
  - "js/app/packages/app/component/settings/SignatureEditor.tsx"
  - "js/app/packages/block-email/component/compose/SignaturePreview.tsx"
severity: user-facing
source: enriched
---

# fix(email): preview signatures on white and inline paragraph margins

[#4442](https://github.com/macro-inc/macro/pull/4442), merged 2026-07-02.

## Symptom

Pasted signatures showed white blocks behind text in dark mode. Sent signatures could also arrive with a large gap between each line.

## Root cause

The editor rendered pasted light backgrounds against the active theme. Quill emitted bare paragraphs, leaving recipients' clients to apply their default margins.

## Fix

`SignatureEditor.css` and `SignaturePreview.tsx` use a white surface with dark text. `SignatureEditor.tsx` inlines zero margins on serialized block elements and restores a line break inside empty paragraphs so intentional blank lines survive.

## How it was found

The PR records testing with a signature copied from Gmail.

## Prevention

No new regression test added.

## Prior art

- [#4408](https://github.com/macro-inc/macro/pull/4408): Prior signature work that this fix follows.
