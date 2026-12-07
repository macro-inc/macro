---
pr: 13851
title: "fix(agent_harness_service): never commit a message whose teammates were not looked up"
date: 2026-12-04
area: "agent_harness_service"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/computers/agent_wake/messages.rs"
  - "services/agent_harness_service/src/computers/agent_wake/messages/test.rs"
  - "postmortems/2026/2026-12-04-pr13851-never-commit-a-message-whose-teammates-were-not-looked-up.md"
severity: user-facing
source: written
---

# fix(agent_harness_service): never commit a message whose teammates were not looked up

[#13851](https://github.com/macro-inc/macro/pull/13851), merged 2026-12-04.

## Symptom

A teammate could miss a message it was mentioned in: when the audience lookup failed three times, the wake was dropped.

## Root cause

`wake_for_message` gave up after `LOOKUP_ATTEMPTS` and returned, and `run` committed the Kafka offset regardless.

## Fix

The lookup is retried with backoff until it succeeds; on shutdown `wake_for_message` returns `ShutDown` and `run` returns without committing, so the message is read again.

## How it was found

Code reading (an audit of the teammate backend).

## Prevention

`messages/test.rs`: a lookup failing five times still wakes the teammate; a shutdown during failing lookups returns `ShutDown` and wakes nobody. The span records `lookup_attempts` and `outcome`.

## Prior art

- #11274: committing an offset before the work started loses the record; commit only what was handled.
