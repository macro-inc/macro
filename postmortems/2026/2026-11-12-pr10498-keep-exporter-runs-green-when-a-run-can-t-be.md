---
pr: 10498
title: "fix(ci): keep exporter runs green when a run can't be traced"
date: 2026-11-12
area: "ci"
crates: []
paths:
  - ".github/workflows/export-ci-telemetry.yml"
  - "infra/stacks/observability/README.md"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry.test.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry_collect.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry_preflight.js"
severity: ci
source: backfilled
---

# fix(ci): keep exporter runs green when a run can't be traced

[#10498](https://github.com/macro-inc/macro/pull/10498), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

`Export CI telemetry` fails on about 40% of its runs every day. On 2026-11-11, 2,168 of its 5,138 runs failed. All 41 failures I sampled (every 54th failed run that day) failed in the preflight step, `Check upstream exporter limits`, with `Job timing is incomplete; retry after GitHub finalizes this attempt`.

The cause is how GitHub dates a job that never ran. A skipped job, or one cancelled before it started, gets a `completed_at` before its `started_at`, usually by one second. Here is a real one from run 43196328304:

```json
{ "conclusion": "skipped", "started_at": "2026-11-12T09:59:32Z", "completed_at": "2026-11-12T09:59:31Z" }
```

The preflight read that as unfinished timing and threw, so the exporter job went red. That happened on:

- runs whose jobs were all skipped (release drift, label checks, fork gate, iOS release on most PR events);
- most PR CI runs, since PR CI skips the jobs a change doesn't touch.

No retry ever came, and nothing had gone wrong: the collector still exported the run's job events, and only the trace was impossible. Runs with 512 or more spans failed the same way.

https://github.com/macro-inc/macro/pull/10482 stopped all-skipped runs from starting the exporter. Runs where a job ran still fail: replayed, 308 of the 510 exporter runs that still start each day (60%) would go red.

## Fix

- `ci_telemetry_preflight.js`:
  - `untraced()` returns why the pinned trace action can't represent the attempt, or null: `over_100_jobs`, `no_conclusion`, `no_job_ran`, `job_unfinished`, `job_never_ran`, `step_timing`, `duplicate_name`, `over_511_spans`. These are the action's assertions plus the two cases where it would send broken spans. The checks are unchanged; the step now skips the trace, logs the reason with `core.info` and ends green instead of throwing.
  - The budget skip keeps its notice. API errors still throw.
- `ci_telemetry_collect.ts`: the `export` line carries `untraced`.
- `ci_telemetry.test.ts`: covers each reason. Every test checks that the step ends green with no annotation and leaves the jobs for the collector, including the real skipped-job dating. Also checks that a failed listing call still fails the step, and that `untraced` reaches the export line. The new preflight tests fail against `main`'s preflight.
- `infra/stacks/observability/README.md`: describes the trace refusal, the dating quirk and the `untraced` values.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/xtask/crates/xtask_workflows/src/workflows/scripts/ci_telemetry.test.ts`

## Prior art

_not recorded_
