---
pr: 1437
title: "fix(properties): say custom task statuses are off instead of status not found"
date: 2026-12-14
area: "properties"
crates:
  - "properties"
  - "web"
  - "sdk"
paths:
  - "apps/web/src/lib/service-clients/service-properties/openapi.json"
  - "crates/databases/properties/core/src/status_options.rs"
  - "crates/databases/properties/core/src/status_options/test.rs"
  - "crates/databases/properties/inbound/src/status_options.rs"
  - "packages/sdk/generated/properties/types.gen.ts"
  - "packages/sdk/specs/properties.json"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "postmortems/2026/2026-12-14-pr1437-say-custom-task-statuses-are-off-instead-of-status-not-found.md"
severity: user-facing
source: written
---

# fix(properties): say custom task statuses are off instead of status not found

[#1437](https://github.com/macro-inc/macro-internal/pull/1437).

## Symptom

A team admin calling `macro.tasks.createStatus` through the SDK got 404 "status not found" for a create, with no hint why.

## Root cause

Status catalog edits are gated by `enable-custom-task-statuses`. With the flag off, `StatusOptionsService::authorize` answered `StatusOptionsError::NotFound` on purpose, to hide the feature, so a caller without the flag got the same answer as one naming a missing status. The SDK docs never mentioned the flag.

## Fix

A new `StatusOptionsError::FeatureDisabled` ("custom task statuses are not enabled for this team"), answered as 403 like the CRM's flag-gated features, and checked before any status lookup on create, update, reorder and archive. A missing status still answers 404. The OpenAPI descriptions and the SDK method docs say the feature must be enabled.

## How it was found

A customer bug report; reading `authorize` showed the flag check returning `NotFound`.

## Prevention

Unit tests in `core/src/status_options/test.rs` cover every edit with the flag off (existing, built-in and missing status) and a missing status with it on; an inbound test pins the 403 and 404 mapping. A flag-gated endpoint should say the feature is off rather than reuse a not-found answer.

## Prior art

None found: no earlier postmortem covers a flag gate answering not found; the gate came in with #975 and #1323.
