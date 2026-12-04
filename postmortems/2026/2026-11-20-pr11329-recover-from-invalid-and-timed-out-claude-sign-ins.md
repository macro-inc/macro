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
source: backfilled
---

# fix(settings): recover from invalid and timed-out Claude sign-ins

[#11329](https://github.com/macro-inc/macro/pull/11329), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Review follow-ups to #11290's Claude sign-in for computers and agent teammates.

- After a code is typed, the Claude CLI's own "Invalid code" ends its sign-in, but harnessd answered `malformed_code`, so the dialog asked the user to paste the same code into a sign-in that no longer existed.
- A control-plane timeout on Complete can fire while the computer is still storing the credential, yet the dialog asked for a new link, throwing that sign-in away.
- The recovery code was a bare string in an untyped JSON body, matched by hand on the web side.
- Guided computer setup closed while the code was checked gave no sign of success; a reserved tab the user closed was reopened through the system browser.

## Fix

- **harnessd:** a code the CLI refuses, including its own "Invalid code", answers `invalid_code`; `malformed_code` stays the shape check before typing. A CLI timeout ends the sign-in and the service answers `sign_in_expired` (410), asking for a new link. harnessd ships in the computer guest image, so this reaches computers with the next image (noted in `crates/harnessd/AGENTS.md`).
- **agent-harness:** sign-in routes return a typed `ClaudeSignInError` with a `SignInRecoveryCode` enum, in the OpenAPI schema and the generated web and SDK types. The enum preserves `rollout_disabled` separately from a missing management right, including on sign-out.
- **web:** a service timeout waiting for the computer on Complete (504) keeps the code for sending again; a timeout reported by the computer asks for a new link; the client parses the generated recovery code and matches it exhaustively; closed guided setup toasts its success; a closed reserved tab stays closed; the tab title is restored only while it is still ours; the complete span records the failure code; the never-aborted signal is gone.


Task: [MACRO-6205](https://macro.com/app/task/01a1f650-9700-71cb-b81e-4d6d9f03d16f)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/computers/core/claude-sign-in-failure.test.ts`
- `apps/web/src/lib/service-clients/service-agent-harness/computer-claude.test.ts`

## Prior art

_not recorded_
