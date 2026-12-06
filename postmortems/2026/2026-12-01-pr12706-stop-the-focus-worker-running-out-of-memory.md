---
pr: 12706
title: "fix(email-focus): stop the focus worker running out of memory behind a backlog"
date: 2026-12-01
area: "email-focus"
crates:
  - "email_focus_worker"
paths:
  - "services/email_focus_worker/src/inbound/kafka_consumer.rs"
severity: user-facing
source: enriched
---

# fix(email-focus): stop the focus worker running out of memory behind a backlog

[#12706](https://github.com/macro-inc/macro/pull/12706), merged 2026-12-01.

## Symptom

The email Focus worker could exhaust memory repeatedly when its Kafka consumer group
fell behind.

## Root cause

It queued one asynchronous commit per event, outpacing broker acknowledgments, and
default prefetch held up to 100,000 records.

## Fix

`services/email_focus_worker/src/inbound/kafka_consumer.rs` bounds prefetch for the
Focus group and commits consumer positions periodically. This bounds queued commit work
while draining a backlog.

## How it was found

A local million-event backlog reproduced a 360–431 MiB drain peak and isolated growth
from the per-event commits.

## Prevention

No new regression test added.

## Prior art

None found.
