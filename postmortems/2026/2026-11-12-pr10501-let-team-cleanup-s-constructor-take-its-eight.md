---
pr: 10501
title: "fix(auth): let team cleanup's constructor take its eight clients"
date: 2026-11-12
area: "auth"
crates:
  - "authentication_service"
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/src/service/test.rs"
  - "services/authentication_service/src/outbound/team_owned_entity_cleanup.rs"
  - "services/authentication_service/src/outbound/team_owned_entity_cleanup/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): let team cleanup's constructor take its eight clients

[#10501](https://github.com/macro-inc/macro/pull/10501), merged 2026-11-12.

## Symptom

Cloud Storage CI failed clippy with `too_many_arguments` on the team cleanup constructor.

## Root cause

Adding a computers client made `TeamOwnedEntityCleanup::new` take eight arguments, above the lint threshold.

## Fix

The constructor adds a reasoned `#[expect]` for one client per cleanup service. The cleanup and worker tests also update their fixtures for the current types.

## How it was found

The Cloud Storage check reported the lint on the default branch.

## Prevention

`team_owned_entity_cleanup/test.rs` adds a no-computers fixture, and `coding_agent_worker/src/service/test.rs` fills new fixture fields.

## Prior art

None found.
