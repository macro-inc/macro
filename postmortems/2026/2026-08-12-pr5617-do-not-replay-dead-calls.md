---
pr: 5617
title: "fix(ios calls): do not replay dead calls"
date: 2026-08-12
area: "ios calls"
crates:
  - "notification"
paths:
  - "crates/notification/src/outbound/mobile.rs"
severity: user-facing
source: enriched
---

# fix(ios calls): do not replay dead calls

[#5617](https://github.com/macro-inc/macro/pull/5617), merged 2026-08-12.

## Symptom

An expired incoming call could ring when a queued VoIP notification was delivered later.

## Root cause

`build_voip_sns_attributes` used the generic APNs TTL attribute, which the VoIP platform application ignored.

## Fix

`notification/src/outbound/mobile.rs` supplies the platform-specific TTL attribute for VoIP pushes. The delivery path can expire the call notification before replaying a stale ring.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
