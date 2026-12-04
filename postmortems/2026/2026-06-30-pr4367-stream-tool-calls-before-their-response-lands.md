---
pr: 4367
title: "fix(chat): stream tool calls before their response lands (macro-2094)"
date: 2026-06-30
area: "chat"
crates: []
paths:
  - "rust/cloud-storage/agent/src/hook.rs"
  - "rust/cloud-storage/agent/src/model/router.rs"
severity: user-facing
source: enriched
---

# fix(chat): stream tool calls before their response lands (macro-2094)

[#4367](https://github.com/macro-inc/macro/pull/4367), merged 2026-06-30.

## Symptom

A pending tool call stayed hidden until the tool finished and its response arrived.

## Root cause

The agent stream in `model/router.rs` depended on the next rig stream yield before forwarding the hook's output.

## Fix

`router.rs` drives the rig stream in a separate task so lifecycle hooks can emit calls immediately. `StreamBridge::sender` lets driver output and hook output use the same ordered channel.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
