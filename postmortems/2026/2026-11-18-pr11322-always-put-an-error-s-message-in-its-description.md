---
pr: 11322
title: "fix(muppet): always put an error's message in its description"
date: 2026-11-18
area: "muppet"
crates:
  - "muppet"
paths:
  - "packages/muppet/core/error.ts"
  - "packages/muppet/core/test/error.test.ts"
severity: user-facing
source: backfilled
---

# fix(muppet): always put an error's message in its description

[#11322](https://github.com/macro-inc/macro/pull/11322), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A starter-agent test (`identity.test.ts`, "an empty identity is refused,
and what was there stays") flaked in CI: the thrown
`markdown: empty identity` came back from `describeError` as a bare `Error`
plus its frames, with no message. `describeError` returned `error.stack`,
and a stack doesn't always start with `Error: <message>`.

## Fix

`describeError` returns the stack when it starts with the error's name and
message. Otherwise it returns the name and message, then the stack. With no
stack, it returns just the name and message. Tests cover a stack without
the message, one with it, and none.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/muppet/core/test/error.test.ts`

## Prior art

_not recorded_
