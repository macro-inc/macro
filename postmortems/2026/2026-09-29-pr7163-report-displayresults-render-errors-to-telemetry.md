---
pr: 7163
title: "fix(web): report DisplayResults render errors to telemetry"
date: 2026-09-29
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.tsx"
  - "apps/web/src/features/dynamic-ui/render.tsx"
severity: user-facing
source: enriched
---

# fix(web): report DisplayResults render errors to telemetry

[#7163](https://github.com/macro-inc/macro/pull/7163), merged 2026-09-29.

## Symptom

An agent's DisplayResults task list fell back to a render error, with no record in frontend telemetry.

## Root cause

List row helpers received an undefined entity. The origin of that data was unrecorded, and both render boundaries swallowed the error after applying their fallbacks.

## Fix

Report exceptions with `Telemetry.error` in `DisplayResultsToolCall.tsx` and `dynamic-ui/render.tsx`. Include the surface or widget context before rendering the existing fallback.

## How it was found

The render failure was visible in an agent session, and a source map identified the failing row helpers.

## Prevention

Added a throwing-view telemetry test in `DisplayResultsToolCall.test.tsx`.

## Prior art

None found.
