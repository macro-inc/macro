---
pr: 10231
title: "fix(email-compose): keep the watermark below long replies"
date: 2026-11-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/watermark.app.e2e.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
severity: user-facing
source: backfilled
---

# fix(email-compose): keep the watermark below long replies

[#10231](https://github.com/macro-inc/macro/pull/10231), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

On free plans, the reply composer drew the "-- Sent with Macro" watermark over the middle of a long reply once the reply box scrolled, instead of after the reply's last line.

The reply editor is a flex item in the reply's height-capped scroll column (`max-h-56`, then 60% of the window once expanded). Its `min-h-8` replaces the automatic minimum height, so the column shrinks the editor's box below its text. The text overflows the box, and the watermark, the next flex item, sits at the end of the shrunken box: inside the reply, wherever the box ended before scrolling. In the real component the editor box measured 376px while its text was 440px.

## Fix

- `views/reply-input.tsx`: the editor keeps its content height (`shrink-0`), so the column scrolls the whole reply with the watermark after it. The new-message body and the phone full-screen reply lay out in normal flow and were not affected.
- `browser-test/recipient-hotkeys-fixture.tsx`: a `free` query switch turns off paid access so the real reply composer shows the watermark.
- `browser-test/watermark.app.e2e.ts`: pastes a long reply and forward, types more lines at the end, scrolls the box to its end, and checks the watermark starts below the last line each time. Runs with `bunx playwright test --config src/features/email-compose/browser-test/playwright.app.config.ts watermark` from `apps/web`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/watermark.app.e2e.ts`

## Prior art

_not recorded_
