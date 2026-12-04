---
pr: 9855
title: "fix(email): show the importance score on every Focus row, except on phones"
date: 2026-11-05
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts"
  - "apps/web/src/features/email-view/browser-test/focus-rows.tsx"
  - "apps/web/src/features/email-view/components/EmailFocusBadges.test.tsx"
  - "apps/web/src/features/email-view/components/EmailFocusBadges.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): show the importance score on every Focus row, except on phones

[#9855](https://github.com/macro-inc/macro/pull/9855), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

The importance score and meter on Focus rows only showed while the list was sorted by importance. The default Most recent order hid them, so most rows never showed a score.

## Fix

Every Focus row now shows the score and five-bar meter on either sort, on desktop and tablet. The meter's look is unchanged.

Phones (touch and under 640px, the repo's `mobile:` variant) leave out the number and bars. Beside a reason and a due date, the meter pushed the due date past the row's edge, by up to 41px at 360px wide, and touch has no tooltip to recover clipped text. Phone rows keep their current layout on both sorts.

The `sort` prop on `EmailFocusScore` and `EmailFocusPreviewLeading` had no remaining reader, so it's gone, along with the browser fixture's own sort buttons.

Proof: drove the real `/app/mail` with a stubbed backend before and after. Meters show on every row at 1440, 1000, 820 touch, 640 touch and 420 non-touch, and on none at 390, 360, 320 and 639 touch. Phone rows look as they did, with due pills unclipped apart from 2px at 320px on one combination, which main has too. The backend-free browser suite passes, 29 passed and 7 skipped by width.

Reviewed with sol-loop: 1 round with gpt-6.1-sol. Sol verdict: approved

Created with Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts`
- `apps/web/src/features/email-view/browser-test/focus-rows.tsx`
- `apps/web/src/features/email-view/components/EmailFocusBadges.test.tsx`

## Prior art

_not recorded_
