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
source: backfilled
---

# fix(computers): mark the setup step that really failed

[#13251](https://github.com/macro-inc/macro/pull/13251), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

MACRO-7381. When an agent teammate's computer was created, started and connected but the agent never reported online (`agent_not_started`), setup showed the failure on **Creating the computer** with "The computer could not be set up" and greyed out every later step. The API sent only the failure's sentence; with no setup step left on a failed computer, the web fell back to the first stage.

## Fix

- `ComputerStatus.failure`: the lifecycle `Failure` kind, beside `failureReason`, present exactly when that is (a give-up with no retry). Regenerated the auth OpenAPI, web client and SDK.
- `failedSetupStage` maps each kind to the stage that stopped:
  - `create` → Creating the computer
  - `power`, `kept_crashing` → Starting up
  - `host_lost`, `setup_exhausted` → Starting up once the guest exists (`harnessId`), else Creating
  - `agent_not_started`, `agent_unsupported` → after Connected to Macro: every computer stage done, and in the agent's DM **Says hello** failed
  - an unknown kind keeps the old fallback.
- Honest copy for the agent case: the step says "Its computer is set up and connected. Retry starts the agent again on it…", and the dialog banner reads "The computer is up, but its agent didn't start".
- Docs: architecture and the settings agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/computers/core/setup-progress.test.ts`
- `apps/web/src/features/settings/core/team-agent-setup.test.ts`

## Prior art

_not recorded_
