---
pr: 8684
title: "fix(macrodb): bound dev replica connections and add memory"
date: 2026-10-26
area: "macrodb"
crates:
  - "document_storage_service"
paths:
  - "docs/development/infrastructure.md"
  - "infra/stacks/macrodb/Pulumi.dev.yaml"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: enriched
---

# fix(macrodb): bound dev replica connections and add memory

[#8684](https://github.com/macro-inc/macro/pull/8684), merged 2026-10-26.

## Symptom

The development read replica repeatedly ran out of memory and terminated backends, interrupting channel list and other reads.

## Root cause

The replica had 4 GiB of RAM, while up to three DSS tasks could each open 100 read-only connections.

## Fix

`infra/stacks/macrodb/Pulumi.dev.yaml` configures an 8 GiB replica. DSS uses a separate 2–20 connection read-only pool in development and records its limits, bounding the steady maximum to 60 connections across three tasks.

## How it was found

The PR records repeated database backend terminations during replica out-of-memory events.

## Prevention

No new regression test added.

## Prior art

None found.
