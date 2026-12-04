---
pr: 5127
title: "fix(kafka): prime oauth before metadata fetch"
date: 2026-07-23
area: "kafka"
crates:
  - "kafka_util"
paths:
  - "crates/kafka_util/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(kafka): prime oauth before metadata fetch

[#5127](https://github.com/macro-inc/macro/pull/5127), merged 2026-07-23.

## Symptom

A Kafka metadata fetch could fail to connect when using OAuth bearer authentication.

## Root cause

The synchronous metadata request ran before the consumer was polled to install its initial OAuth token.

## Fix

`crates/kafka_util/src/lib.rs` polls `consumer.recv()` once before fetching metadata. This initializes the token before the synchronous request.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
