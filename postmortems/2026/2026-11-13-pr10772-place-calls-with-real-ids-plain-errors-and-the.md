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
source: backfilled
---

# fix(starter-agent): place calls with real ids, plain errors, and the current voice

[#10772](https://github.com/macro-inc/macro/pull/10772), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Two bugs an agent teammate hit on dev:

- **"Call me" failed with a raw API error.** The agent's script passed the asking message as `{ channelId, messageId }` instead of `{ channelId, id }`, and an `as any` got it past the type check. The generated client left the missing path parameter as a literal `{id}`, Macro answered 400 "Cannot parse `id` with value `{id}`", and the agent pasted that error to its owner. Its second try, with the right shape, placed the call.
- **A new voice didn't apply.** Macro commits `config/voice.json` to the agent's repository. A call read the voice from the live checkout, which only picks it up at its next pull, so calls kept the old voice until then.

## Fix

- **SDK** (`packages/sdk/src/utils/client.ts`): every request is checked before it's sent. A path that still has a `{param}` throws `GET <path>: no value for <param>` and never goes out.
- **placeCall** (`packages/starter-agent/.../calls/place.ts`): refuses a `message` whose channel or id isn't a UUID, and a `who` that's neither a person nor a channel id, before asking Macro. The refusal names the shape it wants (`{ channelId, id }`). When Macro fails, the agent gets a plain line to pass on; Macro's error stays in the ledger and the log.
- **Docs and prompt**: the placeCall docs and the chat prompt name the message shape. The chat prompt also says never to paste raw errors, status codes or stacks to people.
- **Voice** (`calls/voice-file.ts`): each call runs `git fetch` on the remote's main, with a 5 s limit, and reads `config/voice.json` there. If that fails, it uses the checkout's copy. Calls run in their own process, so the voice is read fresh for each call.
- **Tests:**
  - A call placed through the real SDK with only the network faked: every request carries real ids, and the call starts in the DM.
  - The `{ channelId, messageId }` shape is refused with no request sent.
  - The SDK throws on an unfilled path.
  - The voice is read from the remote, falling back to the checkout.

Existing agent repositories are copies of the template, so they get the starter-agent part only when their repositories are updated. The SDK part reaches them through the computer image.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/unfilled-path.test.ts`
- `packages/starter-agent/behavior/capabilities/calls/test/place-sdk.test.ts`
- `packages/starter-agent/behavior/capabilities/calls/test/place.test.ts`
- `packages/starter-agent/behavior/capabilities/calls/test/voice-file.test.ts`

## Prior art

_not recorded_
