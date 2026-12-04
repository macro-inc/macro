---
pr: 10730
title: "fix(code-mode): stop a program that calls one SDK operation in a loop"
date: 2026-11-16
area: "code-mode"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "code_execution"
  - "sdk"
paths:
  - "crates/agent_code_mode/src/inbound/toolset/shared/entities.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/domain/models.rs"
  - "crates/code_execution/src/domain/service/test.rs"
  - "crates/code_execution/src/outbound/deno.rs"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "packages/sdk/src/entities/email/message.ts"
  - "packages/sdk/src/entities/email/namespace.test.ts"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(code-mode): stop a program that calls one SDK operation in a loop

[#10730](https://github.com/macro-inc/macro/pull/10730), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

An agent asked to turn an email into a task and reminder ran a program that called `email.getThread` 128+ times. It ran until the 30-second deadline and ended with only "Execution timed out", so the agent couldn't tell what went wrong, the session showed a wall of calls, and the request never finished.

Production traces of the session show three programs. The first made 51 one-at-a-time name lookups (`auth.getUserNamesWithEmail`) in under a second. The third paged through workspace search one page at a time (18 pages, about 1.5 s each) and made 128+ SDK calls in all, then was cancelled at 26.6 s. Its other calls (most likely the "Get Thread" reads in the screenshot) don't appear in the traces. So the program walked an auto-paginating search with per-item reads and no stopping point. The program source is not in the traces. The SDK attachments change below is a separate per-message read this investigation turned up; it is not the cause of this run. The "~10k" figure doesn't match: the three runs made about 190 calls.

## Fix

- **SDK (related, not this run's cause):** one read per thread serves the attachments of every sent message in it, for the 50 most recent threads. Drafts, and messages newer than that read, are read fresh.
- **Code-mode sandbox:** the call past `Limits::max_calls_per_operation` stops the run at once with an error that names the operation. Sessions allow 200 calls per operation, routine steps 1000. This also covers programs that catch the error and retry.
- **Near the deadline:** a run that hasn't finished after 50+ calls of one operation stops just before the deadline and names the operation as a likely loop.
- Both errors warn that calls already started (writes included) may have taken effect, and say to check them before running again.
- ExecuteCode's guidance and the code-execution README state the budgets.

Refs MACRO-5492

Macro agent session: https://macro.com/app/agent/f89df089-ef34-55c2-bf90-6dad52418f43
Source (task): https://macro.com/app/task/01a1d63d-88dc-7cb2-a92e-cf3824525172

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/entities/email/namespace.test.ts`

## Prior art

_not recorded_
