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
source: enriched
---

# fix(email-compose): keep the watermark below long replies

[#10231](https://github.com/macro-inc/macro/pull/10231), merged 2026-11-10.

## Symptom

The free-plan watermark could overlay the text of a long reply once the reply editor scrolled.

## Root cause

The editor was a shrinkable child in a capped flex column. Its box could become shorter than its overflowing text, and the watermark followed the box.

## Fix

`views/reply-input.tsx` applies `shrink-0` to the editor. Its box keeps the content height, so the watermark follows the last line inside the scroll column.

## How it was found

The rendered editor box was measured shorter than its text.

## Prevention

`apps/web/src/features/email-compose/browser-test/watermark.app.e2e.ts` covers the watermark below a long reply.

## Prior art

None found.
