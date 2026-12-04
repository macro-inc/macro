---
pr: 10315
title: "fix(macrod): show why an agent adapter install failed"
date: 2026-11-11
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
  - "crates/coding_agent_worker/src/tui/quickstart/test.rs"
  - "crates/coding_agent_worker/src/tui/ui/quickstart.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): show why an agent adapter install failed

[#10315](https://github.com/macro-inc/macro/pull/10315), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

When installing an ACP adapter failed, macrod showed only the last line of npm's output. npm ends with a pointer to its debug log, so the actual error was hidden, and the Quickstart status clipped whatever was left.

## Fix

- Summarize npm's first error lines (without the `npm error` prefix) plus the path of its log, and fall back to the exit status when npm prints nothing.
- Log the full stderr with the package and status.
- Wrap the Quickstart status over a few rows instead of clipping it.
- Tests cover the summary and the wrapped status at 100x40 and 80x24.

Macro agent session: https://macro.com/app/agent/f9a42987-a1f6-5249-9708-b1d4601b862f
Trigger: task_assigned, task https://macro.com/app/task/01a1c6ba-4f4a-7a42-a00b-eb24c1db1b53 (fix(macrod): quickstart adapter install fails and error is not shown)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
