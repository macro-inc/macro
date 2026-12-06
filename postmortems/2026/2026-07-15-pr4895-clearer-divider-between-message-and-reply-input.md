---
pr: 4895
title: "fix(email): clearer divider between message and reply input"
date: 2026-07-15
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/MessageContainer.tsx"
severity: user-facing
source: enriched
---

# fix(email): clearer divider between message and reply input

[#4895](https://github.com/macro-inc/macro/pull/4895), merged 2026-07-15.

## Symptom

The email message and inline reply looked like one block, and attachment pills sat flush against the divider.

## Root cause

The divider in `MessageContainer.tsx` used a low-contrast border and had no attachment-dependent top margin.

## Fix

Use `border-ink/20` for the divider in `apps/web/src/features/block-email/component/MessageContainer.tsx`. Add top spacing when visible, draft, or forwarded attachments are present.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
