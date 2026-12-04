---
pr: 12109
title: "fix(calendar): show the created event in place of the agent's draft"
date: 2026-11-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-reviews/views/review-stack.test.tsx"
  - "apps/web/src/features/agent-reviews/views/review-stack.tsx"
  - "apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/tool-preview.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/DraftComposer.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/EventPreview.css"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/EventPreview.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/event-preview-model.test.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/event-preview-model.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(calendar): show the created event in place of the agent's draft

[#12109](https://github.com/macro-inc/macro/pull/12109), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

When an agent drafts a calendar event as a saved review, its card shows the event form above a small calendar preview, with the draft drawn as a tinted, outlined chip. Once the event was created, from **Create event** on the card or by the agent after the person approved in chat, the real event appeared in the preview as a second, solid chip next to the draft, and the draft stayed. The preview has drawn every real occurrence plus the draft since it was added, so this is not a regression.

## Fix

The confirmed review item already carries the created event (`result: ToolCalendarEvent`), whose `eventId` is the same Macro calendar event id the preview's occurrences carry (`CalendarEvent.eventId`). The preview links the two by that id; there is no fallback on title and time.

```
review item ──result.eventId──▶ CalendarDraftComposer ──createdEventId──▶ CalendarToolEventPreview
                                                                              │
              occurrences with that eventId loaded? ── yes ──▶ draw them, highlighted, no draft
                                                     └─ no ───▶ draw the draft, as before
```

The draft stays until the created event's occurrences reach the preview, so the chip never disappears while the calendar catches up. A dismissed item, or one whose create failed, has no result and keeps the draft.

The created chip looks like every other real event in the preview (its calendar's own fill) and keeps the draft's highlight: full opacity over the dimmed events, raised, with the 2px edge and glow. Only the tinted fill is specific to the draft.

| Draft, nothing created | Created |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-reviews/views/review-stack.test.tsx`
- `apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/tool-preview.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/calendar/event-preview-model.test.ts`

## Prior art

_not recorded_
