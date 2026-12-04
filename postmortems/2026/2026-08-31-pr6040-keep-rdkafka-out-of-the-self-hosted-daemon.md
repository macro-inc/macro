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
source: enriched
---

# fix(agent-trigger): keep rdkafka out of the self-hosted daemon

[#6040](https://github.com/macro-inc/macro/pull/6040), merged 2026-08-31.

## Symptom

The self-hosted daemon's musl build failed on the librdkafka include for `curl/curl.h`.

## Root cause

The required `agent_trigger` dependency on `lexical_client` pulled librdkafka into the daemon through search and notification dependencies.

## Fix

Put the outbound adapter module and its dependency chain behind an opt-in feature in `crates/agent_trigger`. Enable it in the agent trigger and harness services, leaving the daemon on domain events.

## How it was found

The failure surfaced during the musl zigbuild at the librdkafka header include.

## Prevention

No new regression test added.

## Prior art

None found.
