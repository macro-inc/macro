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
source: enriched
---

# fix(soup): publish realtime updates for channel-shared entities

[#6139](https://github.com/macro-inc/macro/pull/6139), merged 2026-09-02.

## Symptom

A document newly shared in a channel could become accessible without a matching Soup realtime update.

## Root cause

The channel consumer generated a patch for the channel event but did not expand referenced documents into their own patches.

## Fix

`soup_realtime/src/inbound/kafka_consumer.rs` adds document patches for attachments and mentions and uses the channel as the access source. That sends the document updates to channel members.

## How it was found

_not recorded_

## Prevention

`crates/soup_realtime/src/inbound/kafka_consumer/test.rs` covers document patches for attachment and posted-message mention events.

## Prior art

None found.
