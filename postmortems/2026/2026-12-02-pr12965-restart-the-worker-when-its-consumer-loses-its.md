---
pr: 12965
title: "fix(email-focus): restart the worker when its consumer loses its group"
date: 2026-12-02
area: "email-focus"
crates:
  - "email_focus_worker"
paths:
  - "docs/runbooks/email-focus.md"
  - "services/email_focus_worker/src/inbound/kafka_consumer.rs"
  - "services/email_focus_worker/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: backfilled
---

# fix(email-focus): restart the worker when its consumer loses its group

[#12965](https://github.com/macro-inc/macro/pull/12965), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

During a broker outage on Nov 30 (every MSK broker reported zero partition
leaders from about 22:27 to 22:50 UTC), the email focus consumer stopped at
22:27 and read nothing more until the next deploy at 00:39, while its group's
lag grew past a million records. The worker's sweeps kept running on schedule,
so the process was alive and only its consumer was stuck.

Every librdkafka group consumer in the cluster did the same thing. Their logs
show the group session timing out at about 22:27, "revoking assignment and
rejoining group" (coordinator `broker -1`). For the next hour they logged
`GroupCoordinator: Timed out ... out-queue` requests every minute, because they
never found the group coordinator again. Those services recovered only when
their tasks were replaced between 23:11 and 23:28. The focus worker runs one
task with no health check, so nothing replaced it.

## Fix

```
every 30 s: assignment().count()
  > 0            -> reset
  == 0           -> start (or keep) the clock
  == 0 for 5 min -> error log, run_focus_consumer returns Err
                    -> try_join! in main fails -> process exits -> ECS starts a new task
```

The group's one member owns every partition of `macro.email`, and joining takes
seconds, so holding no partition for 5 minutes means the member has lost its
group. During a deploy two members split the six partitions, so neither is
left empty.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
