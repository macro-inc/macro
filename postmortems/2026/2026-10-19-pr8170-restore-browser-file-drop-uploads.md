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
source: enriched
---

# fix(desktop): restore browser file drop uploads

[#8170](https://github.com/macro-inc/macro/pull/8170), merged 2026-10-19.

## Symptom

Files dropped from Finder into Markdown and attachment inputs in the macOS app did not upload.

## Root cause

The default Tauri window drop handler intercepted the native event before the existing browser upload directives could run.

## Fix

`tauri.macos.conf.json` disables native drop handling in the macOS window so WKWebView can deliver browser drop events. The platform override retains the other window settings because the configuration merge replaces the window array.

## How it was found

_not recorded_

## Prevention

No new regression test added. The Finder-drop verification walkthrough is recorded in `docs/agent-guide/documents.md`.

## Prior art

None found.
