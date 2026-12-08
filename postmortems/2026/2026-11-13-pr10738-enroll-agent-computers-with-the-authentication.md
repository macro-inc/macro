---
pr: 10738
title: "fix(computers): enroll agent computers with the authentication service's key"
date: 2026-11-13
area: "computers"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/computers.rs"
severity: user-facing
source: enriched
---

# fix(computers): enroll agent computers with the authentication service's key

[#10738](https://github.com/macro-inc/macro/pull/10738), merged 2026-11-13.

## Symptom

An agent computer stayed in Setting up because enrollment failed with `InvalidCredentials`.

## Root cause

The harness operator in `services/agent_harness_service/src/computers.rs` used the harness's internal API key for the authentication service enrollment call.

## Fix

Configure the enrollment client with `authentication_service_secret_key`. It now follows the same credential wiring as other authentication service clients.

## How it was found

The PR body records the invalid credentials error on create attempts in dev.

## Prevention

No new regression test added.

## Prior art

None found.
