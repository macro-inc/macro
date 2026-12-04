---
pr: 7371
title: "fix(home): protect session row arrow styling from regression"
date: 2026-10-02
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/chat-tips.tsx"
  - "apps/web/src/features/home/home-recent-sessions.tsx"
severity: user-facing
source: enriched
---

# fix(home): protect session row arrow styling from regression

[#7371](https://github.com/macro-inc/macro/pull/7371), merged 2026-10-02.

## Symptom

Home session and setup arrows had previously become hard to see after being changed to light colors.

## Root cause

The arrow class was written inline at each rendering site.

## Fix

`apps/web/src/features/home/home-recent-sessions.tsx` and `chat-tips.tsx` extract their arrow classes into named constants. Both constants use `text-ink-extra-muted`.

## How it was found

_not recorded_

## Prevention

The two files document the arrow color invariant next to the constants and their uses.

## Prior art

None found.
