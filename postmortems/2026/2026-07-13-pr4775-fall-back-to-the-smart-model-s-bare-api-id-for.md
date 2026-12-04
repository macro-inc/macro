---
pr: 4775
title: "fix(ai): fall back to the Smart model's bare api id for unroutable model ids"
date: 2026-07-13
area: "ai"
crates:
  - "agent"
paths:
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/test_router.rs"
severity: user-facing
source: enriched
---

# fix(ai): fall back to the Smart model's bare api id for unroutable model ids

[#4775](https://github.com/macro-inc/macro/pull/4775), merged 2026-07-13.

## Symptom

Automations using unroutable legacy model IDs could fail with a model-not-found response.

## Root cause

The fallback in `crates/agent/src/model/router.rs` used the provider-qualified routing string as the native API model name.

## Fix

Construct the fallback from `PredefinedModel::Smart` using the model conversion. It supplies the bare API ID expected by the native provider.

## How it was found

_not recorded_

## Prevention

Update router coverage in `crates/agent/src/test/test_router.rs`.

## Prior art

None found.
