---
pr: 6881
title: "fix(dictation): stop the mic sliding, polish the panel on touch"
date: 2026-09-24
area: "dictation"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/CollapsedInput.tsx"
  - "apps/web/src/components/ui/components/SendButton.tsx"
  - "apps/web/src/features/dictation/components/dictation-controls.tsx"
  - "apps/web/src/features/dictation/components/volume-timeline.tsx"
severity: user-facing
source: backfilled
---

# fix(dictation): stop the mic sliding, polish the panel on touch

[#6881](https://github.com/macro-inc/macro/pull/6881), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `bunx vitest run src/features/dictation src/features/channel/Input src/components/ui src/features/email-compose` — 230 passing.
- `just check` clean.
- Rendered the collapsed composer at 390x844 with and without a draft (mic flush right when empty, mic + send when not), and the recording panel in all three phases. Desktop strip measures identically to before.

Note: the email reply composer also hides its send button on touch when the body is empty, so its trailing controls tighten up the same way.

## Prior art

_not recorded_
