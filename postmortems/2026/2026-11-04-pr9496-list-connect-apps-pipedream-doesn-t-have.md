---
pr: 9496
title: "fix(pipedream_mcp): list Connect apps Pipedream doesn't have"
date: 2026-11-04
area: "pipedream_mcp"
crates:
  - "pipedream_mcp"
  - "src"
paths:
  - "crates/pipedream_mcp/AGENTS.md"
  - "crates/pipedream_mcp/src/outbound/connect.rs"
  - "crates/pipedream_mcp/src/outbound/connect/test.rs"
severity: user-facing
source: enriched
---

# fix(pipedream_mcp): list Connect apps Pipedream doesn't have

[#9496](https://github.com/macro-inc/macro/pull/9496), merged 2026-11-04.

## Symptom

A catalog app without a Pipedream slug did not appear for users of the Connect adapter.

## Root cause

Catalog operations looked up apps only by replacement slugs and dropped entries without them.

## Fix

In `pipedream_mcp/src/outbound/connect.rs`, use the Connect ID as the addressing key when the slug list is empty. Apply the helper to search, retrieval, and slug lookup.

## How it was found

_not recorded_

## Prevention

`crates/pipedream_mcp/src/outbound/connect/test.rs` adds a slugless app to the catalog fixture.

## Prior art

None found.
