---
pr: 9496
title: "fix(connectors): list Connect apps the hosted connector provider doesn't have"
date: 2026-11-04
area: "connectors"
crates:
  - "src"
paths: []
severity: user-facing
source: "written"
---

# fix(connectors): list Connect apps the hosted connector provider doesn't have

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#9496](https://github.com/macro-inc/macro/pull/9496), merged 2026-11-04.

## Symptom

A catalog app without a hosted connector slug did not appear for users of the Connect adapter.

## Root cause

Catalog operations looked up apps only by replacement slugs and dropped entries without them.

## Fix

In the retired connector’s `connect.rs`, use the Connect ID as the addressing key when the slug list is empty. Apply the helper to search, retrieval, and slug lookup.

## How it was found

_not recorded_

## Prevention

The retired connector’s `test.rs` adds a slugless app to the catalog fixture.

## Prior art

None found.
