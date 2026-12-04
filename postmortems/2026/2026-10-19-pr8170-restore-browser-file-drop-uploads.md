---
pr: 8170
title: "fix(desktop): restore browser file drop uploads"
date: 2026-10-19
area: "desktop"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "sdk-docs"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/tauri/src-tauri/tauri.macos.conf.json"
  - "crates/agent_code_mode/src/domain/operations.json"
  - "crates/code_execution/src/outbound/deno/sdk.mjs"
  - "docs/agent-guide/documents.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/README.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityData.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityError.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityErrors.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityResponse.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/GetTrialEligibilityResponses.md"
  - "packages/sdk-docs/reference/generated/auth/types.gen/type-aliases/TrialEligibility.md"
  - "packages/sdk-docs/reference/generated/notification/types.gen/type-aliases/DeviceRequest.md"
severity: user-facing
source: backfilled
---

# fix(desktop): restore browser file drop uploads

[#8170](https://github.com/macro-inc/macro/pull/8170), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Files dragged from Finder into Markdown editors and attachment inputs do not upload in the macOS app. Tauri's default native drop handler consumes them before the shared browser handlers receive events.

## Fix

- Disable native drop interception in the macOS Tauri window configuration so WKWebView delivers file drops to the existing upload handlers. Preserve the shared window settings because Tauri replaces arrays when merging platform configuration.
- Document the native desktop rebuild requirement and the Finder verification walkthrough.
- Regenerate the SDK reference, bundled SDK, and operation catalog for existing trial-eligibility types and the native-call capability field. These outputs were stale on the base branch and blocked the required CI check; SDK source is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
