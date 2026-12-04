---
pr: 12485
title: "fix(calls): encode screen shares at 1080p30 and cap macOS capture size"
date: 2026-12-02
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/desktop-screen-capture.ts"
  - "apps/web/src/features/channel/Call/screen-share.ts"
  - "apps/web/src/features/channel/Call/tests/desktop-screen-capture.test.ts"
  - "apps/web/src/features/channel/Call/tests/screen-share.test.ts"
severity: user-facing
source: enriched
---

# fix(calls): encode screen shares at 1080p30 and cap macOS capture size

[#12485](https://github.com/macro-inc/macro/pull/12485), merged 2026-12-02.

## Symptom

A call participant reported poor video and screen-share quality on fast connections.

## Root cause

The screen-share publisher used the default 1080p15 encoding preset, and the macOS desktop capture was not sized to the encoder.

## Fix

The call client uses a 1080p30 screen-share preset and sets a detail content hint. Desktop capture applies a long-side cap, and screen-share spans record capture settings.

## How it was found

A call report prompted inspection of capture and publish configuration.

## Prevention

`channel/Call/tests/desktop-screen-capture.test.ts` and `screen-share.test.ts` cover capture limits and settings.

## Prior art

- [#9208](https://github.com/macro-inc/macro/pull/9208): Added the macOS screen sharing path being adjusted.
