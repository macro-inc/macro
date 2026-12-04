---
pr: 7667
title: "fix(booking): confirm link details in conversation"
date: 2026-10-06
area: "booking"
crates:
  - "ai_tools"
  - "calendar_scheduling"
  - "docs"
  - "prompt"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/create-booking-link.mdx"
  - "apps/docs/AI/mcp/tools/edit-booking-link.mdx"
  - "apps/web/scripts/generate-dcs-tools.ts"
  - "apps/web/src/features/block-agent/component/parts/ElicitationPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/LiveElicitation.tsx"
  - "apps/web/src/features/scheduling/browser-test/booking-ai.html"
  - "apps/web/src/features/scheduling/browser-test/booking-ai.tsx"
  - "apps/web/src/features/scheduling/components/booking-link-draft-composer.test.tsx"
  - "apps/web/src/features/scheduling/components/booking-link-draft-composer.tsx"
  - "apps/web/src/features/scheduling/core/booking-link.ts"
  - "apps/web/src/features/scheduling/queries/booking-link-review.ts"
  - "apps/web/src/features/scheduling/vitest.config.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/BookingLinks.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/BookingLinks.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/booking-link/ChatCompose.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/booking-link/DraftComposer.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/booking-link/DraftComposer.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/booking-link-history.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/schemas.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/tool.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai_tools/src/test.rs"
  - "crates/ai_tools/src/test/booking_links.rs"
  - "crates/ai_tools/src/user_tool_review/test.rs"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/inbound/toolset.rs"
  - "crates/calendar_scheduling/src/inbound/toolset/create_booking_link.rs"
  - "crates/calendar_scheduling/src/inbound/toolset/edit_booking_link.rs"
  - "crates/calendar_scheduling/src/inbound/toolset/test.rs"
  - "crates/prompt/src/user_tools.rs"
  - "crates/prompt/src/user_tools/test.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(booking): confirm link details in conversation

[#7667](https://github.com/macro-inc/macro/pull/7667), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Booking links now follow conversational confirmation: the agent explains the complete proposal, waits for the user's reply, and saves directly using that reply in `userConfirmation`. Both create and edit reject missing/blank approval and resolve account identities through tools instead of asking for team IDs or JSON.

Removes the booking composer and its execution path. Saved results remain readable, including historical reviewed results; older pending requests can be dismissed without exposing the generic schema form. Authorization, validation, revision fencing and idempotency remain in the scheduling domain service.

Validation:
- 33 calendar_scheduling tests and 24 prompt tests.
- AI host registration and PostgreSQL-to-public-booking integration tests against a fresh isolated local database, with SQLX_OFFLINE unset.
- Scheduling/result and agent elicitation tests; TypeScript checking; generated tool schemas; `just check`.
- Chromium checks: saved URL renders, failures show no form or editable inputs, and no page errors.

The confirmation quote uses the same first-pass gate as confirmed email/calendar tools; it is required and checked for blank text, but is not verified against conversation history.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/parts/ElicitationPart.test.tsx`
- `apps/web/src/features/scheduling/browser-test/booking-ai.html`
- `apps/web/src/features/scheduling/browser-test/booking-ai.tsx`
- `apps/web/src/features/scheduling/components/booking-link-draft-composer.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/BookingLinks.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/booking-link/DraftComposer.test.tsx`

## Prior art

_not recorded_
