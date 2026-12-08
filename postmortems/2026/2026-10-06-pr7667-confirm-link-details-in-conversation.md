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
source: enriched
---

# fix(booking): confirm link details in conversation

[#7667](https://github.com/macro-inc/macro/pull/7667), merged 2026-10-06.

## Symptom

The booking-link workflow opened a separate review form for approval.

## Root cause

Create and edit used a booking composer and elicitation path instead of accepting an explicit approval in conversation.

## Fix

The booking tools accept `userConfirmation` and reject blank approval. `LiveElicitation.tsx` removes the booking composer route and lets users dismiss historical pending reviews. The generated tool renderer handles stored booking results.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
