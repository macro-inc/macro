---
pr: 10833
title: "fix(channel_bots): leave replies to a client's comment to that client"
date: 2026-11-16
area: "channel_bots"
crates:
  - "channel_bots"
paths:
  - "crates/channel_bots/AGENTS.md"
  - "crates/channel_bots/src/domain/trigger_detector.rs"
  - "crates/channel_bots/src/domain/trigger_detector/tests.rs"
severity: user-facing
source: enriched
---

# fix(channel_bots): leave replies to a client's comment to that client

[#10833](https://github.com/macro-inc/macro/pull/10833), merged 2026-11-16.

## Symptom

Replying to a task comment posted by an external client agent could trigger the app's own AI to answer in its place.

## Root cause

`transcript_message` in `trigger_detector.rs` classified the shared bot identity as the app AI even when `triggered_via` identified an external client.

## Fix

The transcript attributes those comments to the client and excludes them from implicit app-AI replies. An explicit mention still invokes the app AI.

## How it was found

_not recorded_

## Prevention

`crates/channel_bots/src/domain/trigger_detector/tests.rs` covers client replies, transcript labels, and explicit mentions.

## Prior art

None found.
