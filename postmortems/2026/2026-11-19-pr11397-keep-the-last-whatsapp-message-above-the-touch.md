---
pr: 11397
title: "fix(external-chat): keep the last WhatsApp message above the touch composer"
date: 2026-11-19
area: "external-chat"
crates:
  - "web"
paths:
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
severity: user-facing
source: enriched
---

# fix(external-chat): keep the last WhatsApp message above the touch composer

[#11397](https://github.com/macro-inc/macro/pull/11397), merged 2026-11-19.

## Symptom

The newest WhatsApp messages could sit behind the floating composer on tablets and wide phones. A growing draft could also obscure them.

## Root cause

The timeline applied bottom inset only at the phone breakpoint, and bottom pinning observed content size without observing the changed inset.

## Fix

Reserve the floating composer inset on touch layouts. Keep a pinned timeline at the bottom when the composer changes the inset.

## How it was found

_not recorded_

## Prevention

Updated touch coverage in `apps/web/tests/functional/whatsapp-linked.spec.ts`.

## Prior art

None found.
