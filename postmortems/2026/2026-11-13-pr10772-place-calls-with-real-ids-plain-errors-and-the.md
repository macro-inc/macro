---
pr: 10772
title: "fix(starter-agent): place calls with real ids, plain errors, and the current voice"
date: 2026-11-13
area: "starter-agent"
crates:
  - "sdk"
  - "starter-agent"
paths:
  - "packages/sdk/src/utils/client.ts"
  - "packages/sdk/tests/unfilled-path.test.ts"
  - "packages/starter-agent/behavior/capabilities/calls/DESIGN.md"
  - "packages/starter-agent/behavior/capabilities/calls/capabilities/ledgers.ts"
  - "packages/starter-agent/behavior/capabilities/calls/context/voice.ts"
  - "packages/starter-agent/behavior/capabilities/calls/place.ts"
  - "packages/starter-agent/behavior/capabilities/calls/test/place-sdk.test.ts"
  - "packages/starter-agent/behavior/capabilities/calls/test/place.test.ts"
  - "packages/starter-agent/behavior/capabilities/calls/test/voice-file.test.ts"
  - "packages/starter-agent/behavior/capabilities/calls/voice-file.ts"
  - "packages/starter-agent/behavior/capabilities/chat/prompt.ts"
severity: user-facing
source: enriched
---

# fix(starter-agent): place calls with real ids, plain errors, and the current voice

[#10772](https://github.com/macro-inc/macro/pull/10772), merged 2026-11-13.

## Symptom

An agent call could fail with an unfilled identifier in its request path, and a newly selected voice could be ignored until the checkout updated.

## Root cause

The call script supplied the wrong message reference field, and the SDK sent unresolved placeholders. Voice configuration came from the local checkout.

## Fix

`packages/sdk/src/utils/client.ts` rejects unfilled path parameters before sending. The call capability uses the correct message reference, presents plain errors, and reads the voice from committed repository configuration.

## How it was found

Both failures were observed while exercising agent calls in development.

## Prevention

`sdk/tests/unfilled-path.test.ts` and the call capability's `place-sdk.test.ts`, `place.test.ts`, and `voice-file.test.ts` cover validation, call placement, and voice selection.

## Prior art

None found.
