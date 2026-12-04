---
pr: 6139
title: "fix(soup): publish realtime updates for channel-shared entities"
date: 2026-09-02
area: "soup"
crates:
  - "soup_realtime"
paths:
  - "crates/soup_realtime/src/inbound/kafka_consumer.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup): publish realtime updates for channel-shared entities

[#6139](https://github.com/macro-inc/macro/pull/6139), merged 2026-09-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Currently sharing a channel message with an attached document does not produce a kafka event for the document which is now accessible to members of the channel. This PR changes the soup realtime consumer to produce an event for the newly visible document

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
