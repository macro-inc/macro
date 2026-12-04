---
pr: 839
title: "fix: non-null assertions + channel type serialization"
date: 2026-01-07
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/WhichKey.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/block-pdf/PdfViewer/InternalPDFViewer.ts"
  - "js/app/packages/core/component/NotificationRenderer.tsx"
  - "js/app/packages/notifications/notification-preview.ts"
  - "js/app/packages/service-clients/service-notification/generated/schemas/channelType.ts"
  - "js/app/packages/service-clients/service-notification/openapi.json"
  - "js/app/packages/websocket/tests/websocket-builder.test.ts"
severity: user-facing
source: enriched
---

# fix: non-null assertions + channel type serialization

[#839](https://github.com/macro-inc/macro/pull/839), merged 2026-01-07.

## Symptom

Direct-message notifications rendered previews that the channel-type check was supposed to hide.

## Root cause

In `notifications/notification-preview.ts`, the preview visibility checks compared `channelType` with `direct_message` instead of the serialized `directMessage`.

## Fix

The three preview branches now check the camel-case value. The diff also adds non-null assertions at existing accesses in `WhichKey.tsx`, `layoutManager.ts`, `InternalPDFViewer.ts`, and `NotificationRenderer.tsx`.

## How it was found

_not recorded_

## Prevention

`websocket/tests/websocket-builder.test.ts` adds type assertions around the existing options and listener checks.

## Prior art

None found.
