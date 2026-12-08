---
pr: 9747
title: "fix(connectors): turn an app on when it is connected again"
date: 2026-11-05
area: "connectors"
crates:
  - "src"
paths: []
severity: user-facing
source: "written"
---

# fix(connectors): turn an app on when it is connected again

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#9747](https://github.com/macro-inc/macro/pull/9747), merged 2026-11-05.

## Symptom

Reconnecting a disabled integration could finish OAuth and still show a failure every time.

## Root cause

The connection completion methods in the retired connector’s `connect.rs` reused the disabled flag. A disabled result was then interpreted as unsuccessful by the app.

## Fix

The retired provider’s connection completion method and `complete_connect_connection` write `enabled: true` after a completed connection. The recovery path uses the same enabled completion.

## How it was found

_not recorded_

## Prevention

The retired connector’s `test.rs` now expects reconnecting to enable the app.

## Prior art

None found.
