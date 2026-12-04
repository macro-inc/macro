---
pr: 6040
title: "fix(agent-trigger): keep rdkafka out of the self-hosted daemon"
date: 2026-08-31
area: "agent-trigger"
crates:
  - "agent_harness_service"
  - "agent_trigger"
  - "agent_trigger_service"
paths:
  - "crates/agent_trigger/Cargo.toml"
  - "crates/agent_trigger/src/lib.rs"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_trigger_service/Cargo.toml"
severity: user-facing
source: backfilled
---

# fix(agent-trigger): keep rdkafka out of the self-hosted daemon

[#6040](https://github.com/macro-inc/macro/pull/6040), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Implicit quote-reply detection added lexical_client to agent_trigger as a required dep. That pulls models_search → notification → rdkafka into coding_agent_worker, so the musl zigbuild dies on librdkafka 2.12's unconditional curl/curl.h include.

Gate the outbound adapters behind a feature. The trigger and harness services enable it; the daemon only needs domain events.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
