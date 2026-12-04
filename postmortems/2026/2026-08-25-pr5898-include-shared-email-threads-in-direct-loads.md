---
pr: 5898
title: "fix(graphql): include shared email threads in direct loads"
date: 2026-08-25
area: "graphql"
crates:
  - "graphql_soup"
paths:
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/loaders/test.rs"
severity: user-facing
source: backfilled
---

# fix(graphql): include shared email threads in direct loads

[#5898](https://github.com/macro-inc/macro/pull/5898), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes an issue where graphql requests for shared emails would not resolve because we were implcitly querying for non-shared emails

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
