---
pr: 11267
title: "fix(calendar): let the projection relay alone publish an Outlook copy's changes"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/config.rs"
severity: user-facing
source: enriched
---

# fix(calendar): let the projection relay alone publish an Outlook copy's changes

[#11267](https://github.com/macro-inc/macro/pull/11267), merged 2026-11-18.

## Symptom

An Outlook calendar edit could publish two change events and trigger duplicate search indexing.

## Root cause

The Outlook mutation published directly and also enqueued a projection outbox row whose relay published the same change later.

## Fix

Remove direct publication for Outlook copies in `calendar_events/src/domain/mutations.rs`. Let the projection relay publish and refresh Outlook changes, while Google copies keep their existing mutation path.

## How it was found

_not recorded_

## Prevention

Update `crates/calendar_events/src/domain/mutations/test.rs` for the provider-specific event behavior.

## Prior art

- [#11259](https://github.com/macro-inc/macro/pull/11259): It removed the duplicate viewer refresh from the same Outlook mutation flow.
