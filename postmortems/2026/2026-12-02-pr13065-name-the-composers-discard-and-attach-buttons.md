---
pr: 13065
title: "fix(email): name the composers' discard and attach buttons"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/compose-toolbar.test.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/reply-input-close.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
severity: user-facing
source: enriched
---

# fix(email): name the composers' discard and attach buttons

[#13065](https://github.com/macro-inc/macro/pull/13065), merged 2026-12-02.

## Symptom

Screen readers announced the icon-only Discard and Attach controls in email compose as unnamed buttons.

## Root cause

The reply and draft toolbars supplied tooltips without accessible button labels.

## Fix

In `compose-toolbar.tsx` and `reply-input.tsx`, each control gets an `aria-label` matching its tooltip. The reply label still follows whether the draft is saved.

## How it was found

_not recorded_

## Prevention

`compose-toolbar.test.tsx` and `reply-input-close.test.tsx` locate the actions by their accessible names.

## Prior art

None found.
