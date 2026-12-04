---
pr: 13251
title: "fix(computers): mark the setup step that really failed"
date: 2026-12-03
area: "computers"
crates:
  - "hosted_runtimes"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/settings/computers/core/setup-progress.test.ts"
  - "apps/web/src/features/settings/computers/core/setup-progress.ts"
  - "apps/web/src/features/settings/core/team-agent-setup.test.ts"
  - "apps/web/src/features/settings/core/team-agent-setup.ts"
  - "apps/web/src/lib/i18n/locales/en/computers.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/computerStatus.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/computerStatusFailure.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/failure.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/hosted_runtimes/src/domain/lifecycle.rs"
  - "crates/hosted_runtimes/src/domain/models.rs"
  - "crates/hosted_runtimes/src/domain/operator/test.rs"
  - "docs/agent-guide/settings.md"
  - "docs/architecture/macro-computers.md"
  - "packages/sdk/generated/auth/index.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
severity: user-facing
source: enriched
---

# fix(computers): mark the setup step that really failed

[#13251](https://github.com/macro-inc/macro/pull/13251), merged 2026-12-03.

## Symptom

Setup reported a computer creation failure when the computer was connected and its agent had never come online.

## Root cause

The API exposed only a failure sentence. With no active progress step, the frontend fell back to the first stage.

## Fix

`ComputerStatus` exposes the lifecycle failure kind. `setup-progress.ts` and `team-agent-setup.ts` map it to the actual failed step, including an agent startup failure after a successful connection.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/computers/core/setup-progress.test.ts`, `apps/web/src/features/settings/core/team-agent-setup.test.ts`, and `crates/hosted_runtimes/src/domain/operator/test.rs` update failure mapping coverage.

## Prior art

None found.
