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
source: enriched
---

# fix(email-focus): restart the worker when its consumer loses its group

[#12965](https://github.com/macro-inc/macro/pull/12965), merged 2026-12-02.

## Symptom

The email focus worker stopped reading Kafka during a broker outage and did not recover until redeploy, although sweeps kept running.

## Root cause

The consumer lost its partition assignment and kept trying to rejoin. The main process did not exit while the other loops stayed healthy.

## Fix

The focus consumer checks its partition assignment and fails after five continuous minutes without one. The process exits so the scheduler can replace the task.

## How it was found

Production logs showed the assignment loss during the outage and lag growing past one million records before redeploy.

## Prevention

`services/email_focus_worker/src/inbound/kafka_consumer/test.rs` covers sustained assignment loss and recovery of an assignment.

## Prior art

None found.
