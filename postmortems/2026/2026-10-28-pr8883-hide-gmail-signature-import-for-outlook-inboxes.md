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
source: enriched
---

# fix(email): hide Gmail signature import for Outlook inboxes

[#8883](https://github.com/macro-inc/macro/pull/8883), merged 2026-10-28.

## Symptom

Outlook inbox settings offered a Gmail-only signature import and Gmail-specific instructions.

## Root cause

`SignatureSection` offered import without checking the connected provider.

## Fix

Gate the signature import action on the `GMAIL` provider in `SignatureSection.tsx`, including for custom domains. Use provider-neutral shared instructions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
