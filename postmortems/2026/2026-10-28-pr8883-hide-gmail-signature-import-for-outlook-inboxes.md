---
pr: 8883
title: "fix(email): hide Gmail signature import for Outlook inboxes"
date: 2026-10-28
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/settings/SignatureSection.tsx"
  - "apps/web/src/features/settings/browser-test/signatures/fixture.tsx"
  - "apps/web/src/features/settings/components/signature-workspace.tsx"
  - "apps/web/src/features/settings/email-settings.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(email): hide Gmail signature import for Outlook inboxes

[#8883](https://github.com/macro-inc/macro/pull/8883), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Outlook inboxes show a Gmail-only signature import action and instructions,
even though their signatures must be entered in Rich text or HTML.

## Fix

- Offer Gmail import only for Gmail inboxes, using the connected provider so
  Gmail accounts on custom domains still support import.
- Keep shared signature and account instructions provider-neutral.
- Document the mixed-provider behavior in the web guide and settings walkthrough.

Local app screenshots with fixture inboxes (tailnet access):
[desktop](http://100.118.55.19:8725/gab-signature-provider-after-desktop.png),
[phone](http://100.118.55.19:8725/gab-signature-provider-after-phone.png).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/signatures/fixture.tsx`

## Prior art

_not recorded_
