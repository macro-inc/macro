---
pr: 5560
title: "fix(activity): restore cfg gate stolen by the activity module insertion"
date: 2026-08-11
area: "activity"
crates:
  - "call"
  - "channels"
  - "chat"
  - "projects"
paths:
  - "crates/call/src/domain/mod.rs"
  - "crates/channels/src/domain/mod.rs"
  - "crates/chat/src/domain.rs"
  - "crates/projects/src/domain.rs"
severity: user-facing
source: enriched
---

# fix(activity): restore cfg gate stolen by the activity module insertion

[#5560](https://github.com/macro-inc/macro/pull/5560), merged 2026-08-11.

## Symptom

_not recorded_

## Root cause

In `crates/projects/src/domain.rs`, `#[cfg(feature = "service")]` had attached to `activity` instead of `entity_mutation`.

## Fix

`crates/projects/src/domain.rs` puts the service gate back on `entity_mutation`. The call, channel, and chat module files also return Kafka documentation comments to the event modules they describe.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
