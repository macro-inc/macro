---
pr: 11329
title: "fix(settings): recover from invalid and timed-out Claude sign-ins"
date: 2026-11-20
area: "settings"
crates:
  - "agent_harness_service"
  - "harnessd"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/settings/computers/core/claude-sign-in-failure.test.ts"
  - "apps/web/src/features/settings/computers/core/claude-sign-in-failure.ts"
  - "apps/web/src/features/settings/computers/views/claude-sign-in-flow.tsx"
  - "apps/web/src/features/settings/computers/views/computer-setup-dialog.tsx"
  - "apps/web/src/lib/i18n/locales/en/computers.ts"
  - "apps/web/src/lib/queries/computers/claude.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/computer-claude.test.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/computer-claude.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/claudeSignInError.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/claudeSignInErrorCode.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/signInRecoveryCode.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/harnessd/AGENTS.md"
  - "crates/harnessd/src/claude.rs"
  - "crates/harnessd/src/claude/screen.rs"
  - "crates/harnessd/src/claude/test.rs"
  - "docs/agent-guide/settings.md"
  - "packages/sdk/generated/agent-harness/index.ts"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/api/swagger.rs"
  - "services/agent_harness_service/src/computers/claude.rs"
  - "services/agent_harness_service/src/computers/claude/test.rs"
severity: user-facing
source: enriched
---

# fix(settings): recover from invalid and timed-out Claude sign-ins

[#11329](https://github.com/macro-inc/macro/pull/11329), merged 2026-11-20.

## Symptom

Claude computer sign-in could ask for the same rejected code after the CLI had already ended the session. A control-plane timeout could also discard a sign-in still completing on the computer.

## Root cause

The CLI refusal was classified as `malformed_code`, and the frontend treated a completion timeout as a request to restart.

## Fix

`harnessd` distinguishes invalid codes from malformed input and expired sessions. The harness exposes typed recovery codes, and the web dialog handles a completion timeout separately from a CLI rejection.

## How it was found

_not recorded_

## Prevention

`crates/harnessd/src/claude/test.rs`, `services/agent_harness_service/src/computers/claude/test.rs`, and the web `claude-sign-in-failure.test.ts` and `computer-claude.test.ts` cover error classification and recovery.

## Prior art

- [#11290](https://github.com/macro-inc/macro/pull/11290): Introduced the Claude computer and teammate sign-in flow.
