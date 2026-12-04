---
pr: 6542
title: "fix(mobile): ask ai attach button"
date: 2026-09-17
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.model.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.tsx"
  - "bun.lock"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(mobile): ask ai attach button

[#6542](https://github.com/macro-inc/macro/pull/6542), merged 2026-09-17.

## Symptom

The Ask AI attachment button used an indirect menu flow on touch devices.

## Root cause

The touch branch in `ChatInput.tsx` opened a menu and excluded the file input, so it could not open the native picker from the initial tap.

## Fix

Keep the file input mounted for touch devices and synchronously click it directly from the attachment button. Remove the old attach menu from that composer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
