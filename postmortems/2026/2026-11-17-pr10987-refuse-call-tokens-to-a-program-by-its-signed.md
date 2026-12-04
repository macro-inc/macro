---
pr: 10987
title: "fix(call): refuse call tokens to a program by its signed claims"
date: 2026-11-17
area: "call"
crates:
  - "call"
  - "sdk"
paths:
  - "crates/call/AGENTS.md"
  - "crates/call/src/inbound/axum_router.rs"
  - "crates/call/src/inbound/axum_router/meetings.rs"
  - "crates/call/src/inbound/axum_router/test.rs"
  - "docs/design/sdk-calls.md"
  - "packages/sdk/src/entities/calls/call-record.ts"
  - "packages/sdk/src/entities/channels/channel.ts"
  - "packages/sdk/src/entities/meetings/meeting.ts"
severity: user-facing
source: backfilled
---

# fix(call): refuse call tokens to a program by its signed claims

[#10987](https://github.com/macro-inc/macro/pull/10987), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

The call token routes refused only requests that carry `x-macro-code-execution`. Inside the code-mode sandbox the runtime's `fetch` forces that header onto every SDK request. But any program credential used outside that wrapper got a call token: one signed for an agent, or for a routine run. That token reaches the model and the transcript, lives six hours, and cannot be revoked.

## Fix

- Four routes now refuse `macro_authorization::is_program_run` (#10941) before any flag lookup or service call:
  - `GET /call/{channel_id}`
  - `POST /call/{channel_id}`
  - `POST /call/record/{call_id}/join`
  - `POST /call/meetings/join/{token}`

  The check is the credential's signed `agent_id` or `routine_id`, or the header. The 403 tells the model to have the user start or join the call in Macro, and logs one structured warning.
- **Behaviour change:** an agent-signed credential can no longer join a call, and a routine-signed one can no longer start or join one. Before, only the header stopped them. Nothing shipped relies on either:
  - A person's own session or API key still joins as the person.
  - An agent account's own API key, which the starter agent uses, still joins as that account.
  - The removed test's "session with an `agent_id`" credential cannot be minted in production.
- The guest join (`POST /call/join/{token}`) carries no credential, so it keeps the header check.
- The SDK doc comments for `startCall`, `CallRecord.join` and `Meeting.join` now state the refusal in their first sentence, because that sentence is what the code-mode index shows. `crates/call/AGENTS.md` and `docs/design/sdk-calls.md` are updated to match.

Red/green: `token_routes_refuse_a_programs_signed_credential_without_the_header` failed on main, because the mock service was called, and passes with this change.

Not covered, for follow-ups:
- Call records carry presigned recording URLs, and the SDK exposes them to programs.
- Meeting responses carry `shareToken`. A program outside the sandbox wrapper could use it to get a guest token with no credential.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
