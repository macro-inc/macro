---
pr: 10760
title: "fix(calendar): attribute runtime starvation and trace worker rounds"
date: 2026-11-13
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
  - "macro_tower_layers"
paths:
  - ".agents/rules/observability.md"
  - "Cargo.lock"
  - "crates/calendar_events/src/domain/mutations/replacement.rs"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/macro_tower_layers/Cargo.toml"
  - "crates/macro_tower_layers/src/lib.rs"
  - "crates/macro_tower_layers/src/test.rs"
  - "crates/macro_tower_layers/src/thread_cpu.rs"
  - "crates/macro_tower_layers/src/thread_cpu/test.rs"
  - "docs/runbooks/agent-harness-runtimes.md"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/Cargo.toml"
  - "services/calendar_service/src/calendar_outbox.rs"
  - "services/calendar_service/src/calendar_outbox/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): attribute runtime starvation and trace worker rounds

[#10760](https://github.com/macro-inc/macro/pull/10760), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

calendar-service logs `tokio runtime starvation detected` about 3,000 times a day in production and 2,500 to 2,900 in dev. The watchdog (`macro_tower_layers::spawn_starvation_detector`) ticks every 250 ms and warns when a tick is more than 5 ms late. The working theory was blocking or CPU-heavy work holding the runtime's worker threads. Production logs, metrics and spans say otherwise for most warnings.

**Most warnings are the Fargate task running out of CPU quota, not a task holding a worker.**

- The task is 0.5 vCPU in prod and 0.25 vCPU in dev (`ecs.fargate.cpu.task.limit`). That quota is shared with the Datadog agent and log router sidecars, on a VM that shows 2 CPUs. Linux enforces it per 100 ms period. Two busy cores spend a 50 ms quota in 25 ms of wall time, and then every thread in the task waits for the next period.
- That produces a fixed signature, and the warnings show it. Each task logs one constant delay: 29 ms on the current prod task, 33 to 34 ms and 48 to 49 ms on the previous two, 40 to 45 ms on dev tasks. Over six hours, 919 of 924 of those warnings fell on one of the detector's two 500 ms phases and none on the other. 250 ms ticks against a 100 ms period alternate between two positions in the period: the late one waits until the quota refills, the early one does not.
- That class is 85% of prod warnings and 72% of dev's. In dev, 70% of it falls in the first two minutes after a task starts: the service and its sidecars boot together on 0.25 vCPU after every deploy. In prod, the warning rate per 10 minutes follows the service container's CPU (r = 0.66). The container averages 115 to 140 millicores, against a 500-millicore task.
- The rest are 5 to 25 ms delays. About 80% of them land in seconds 0 to 2 of a wall-clock minute, when calendar-service starts no spans and schedules nothing. They look like CPU contention from outside the process.
- The 40-second dev stall that prompted this (slow primary-key updates and commits) has no starvation warning above 27 ms in its window. The runtime was not stalled then.

Moving work to `spawn_blocking` would not change the main class: blocking threads draw on the same quota. The fix for it is task sizing, which is an infrastructure change and is not in this PR (see Follow-ups).

Two gaps also made this slow to find. The warning said nothing about why a tick was late. And calendar-service's scheduler loop was wrapped whole in `#[tracing::instrument]`, so its span never closed and none of its rounds reached Datadog as a finished trace. `drain_calendar` spans did not show up once in six hours of prod spans.

## Fix

```
tick due ──late──> warn { delay_ms, actual_ms, cpu_wait_ms, cpu_run_ms }

cpu_wait_ms (longest single-thread wait) >= delay_ms
    -> threads got no CPU: quota spent for the period (one constant delay
       per task), or every CPU busy with this or another process's work
cpu_wait_ms well below delay_ms
    -> a task held a runtime thread; cpu_run_ms (all threads, over
       actual_ms) tells a CPU burst from a thread blocked off the CPU
```

On each tick the detector reads `/proc/self/task/*/schedstat`, which holds each thread's time on a CPU and time waiting on a run queue. It keeps the values per thread id. For a late tick it reports the longest any one thread waited in the interval, and the CPU all threads ran, summed from per-thread differences. Time spent throttled by a cgroup quota counts as run-queue wait. That works without seeing the task-level cgroup from inside the container.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
