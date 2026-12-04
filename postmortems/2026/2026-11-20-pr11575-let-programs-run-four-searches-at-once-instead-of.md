---
pr: 11575
title: "fix(code-mode): let programs run four searches at once instead of one"
date: 2026-11-20
area: "code-mode"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "sdk"
  - "search_service"
  - "system_skills"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/SKILL.md"
  - "crates/agent_code_mode/src/inbound/toolset/shared/program.md"
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/system_skills/src/compose_routines/instructions.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(code-mode): let programs run four searches at once instead of one

[#11575](https://github.com/macro-inc/macro/pull/11575), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Code-mode programs in production are currently told to run Macro searches one after another, never with `Promise.all` (#11548, shipped in the last release), and they do: in the first two hours after it shipped no program that searched had two searches in flight, where in the same hours the day before 3 of 7 programs with several searches did. A program has 30 seconds. Replaying a week of production programs' real search timings (13 to 20 Nov, before #11548 shipped: 2,405 programs that searched, 17,408 searches) shows one search at a time is the worst setting there is: it pushes the most programs past the deadline. This relaxes the guidance and lets the SDK run four searches at once, which cuts the programs the deadline newly cuts off by more than half compared with one at a time.

Runs newly past 30 s in a week, of the 2,405 that searched (163 of them time out already):

| Searches at once | Best estimate | Floor | Literal | Programs that end later | Added time p50 / p90 |
| --- | --- | --- | --- | --- | --- |
| unbounded (before #11548) | 0 | 0 | 0 | 0 | |
| 1 (production now) | 123 | 7 | 178 | 289-299 | 17 s / 89-107 s |
| 2 (SDK limit on main, #11556) | 85-96 | 11 | 124 | 260 | 10 s / 51 s |
| 3 | 57-64 | 10 | 93 | 212-220 | 8-10 s / 43 s |
| **4 (this PR)** | **52-54** | 16 | 72 | 165-175 | 7-10 s / 43 s |
| 8 | 35 | 13 | 31 | 105-106 | 10-12 s / 36 s |

Each program's searches replay in their real call order: a search that started after another ended waits for it, at most k run at once in call order, and the program ends later by the largest delay of any search. The models differ in how long a search takes once fewer run beside it:

- **Literal**: each search keeps its real duration. This overstates the cost, because a burst slows its own searches: a search with 20 or more of its program's searches in flight took a median 2.8 s, one running alone 0.45 s.
- **Best estimate**: a search that ran with more than k of its program's searches in flight takes a duration drawn from searches that ran with k or fewer in the same hour (two seeds; the ranges are the two). At 8 it can exceed the literal, since a draw can be slower than the burst's own search.
- **Floor**: duration times k over the program's searches in flight, as if a burst's slowness were all its own.

Programs that end later and their added time are from the best estimate. Past four the curve flattens; what remains are programs with 60 to 400 searches, which no small limit fits into 30 s, so the guidance keeps asking for fewer searches. Nearly every program run is in the sample (23.7k indexed runs against 23.4k unsampled queue spans), and retained traces carry all their searches.

The per-caller server lane (#11555) stays at two per process: across three to seven processes a caller can still run six or more at once, above four, and the load balancer spreads a program's requests across them. When three of a program's four searches land on one process, the third waits there for one of the

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/11575)._

## Fix

- `program.md` (with the generated tool types that copy it), `SKILL.md` and the SDK's search guide no longer forbid running searches together: they keep one `macro.search.all` across kinds and no near-duplicate queries for one question, and say the SDK runs at most four at once and queues the rest.
- The search guide's example runs its queries together again, keeping each query's error and partial evidence; the compose-routines example looks its two channels up together again.
- `bootstrap.mjs`: `SEARCHES_IN_FLIGHT` 2 → 4, with the code execution and SDK guides updated.
- The search lane's 429 message no longer tells programs to run searches one after another.
- A Deno test runs a program that sends six searches at once and checks that exactly four reach the server before any is answered and the rest follow.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
