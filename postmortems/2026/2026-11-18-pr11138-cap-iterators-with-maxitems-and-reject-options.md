---
pr: 11138
title: "fix(sdk): cap iterators with maxItems and reject options they do not take"
date: 2026-11-18
area: "sdk"
crates:
  - "sdk"
  - "sdk-mcp"
paths:
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/package.json"
  - "packages/sdk/src/entities/agent-sessions/activity.ts"
  - "packages/sdk/src/entities/agent-sessions/agent-session.ts"
  - "packages/sdk/src/entities/calendar/namespace.ts"
  - "packages/sdk/src/entities/calls/call-record.ts"
  - "packages/sdk/src/entities/channels/channel.ts"
  - "packages/sdk/src/entities/channels/namespace.test.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/sdk/src/entities/chats/chat.ts"
  - "packages/sdk/src/entities/chats/namespace.ts"
  - "packages/sdk/src/entities/crm-email-privacy/email-privacy.ts"
  - "packages/sdk/src/entities/crm/company.ts"
  - "packages/sdk/src/entities/crm/namespace.ts"
  - "packages/sdk/src/entities/crm/pipeline.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/documents/namespace.ts"
  - "packages/sdk/src/entities/email/namespace.ts"
  - "packages/sdk/src/entities/email/thread.ts"
  - "packages/sdk/src/entities/external-chat/chat.ts"
  - "packages/sdk/src/entities/initiatives/initiative.ts"
  - "packages/sdk/src/entities/initiatives/namespace.ts"
  - "packages/sdk/src/entities/notifications/namespace.ts"
  - "packages/sdk/src/entities/notifications/notification.ts"
  - "packages/sdk/src/entities/passwords/namespace.ts"
  - "packages/sdk/src/entities/projects/namespace.ts"
  - "packages/sdk/src/entities/projects/project.ts"
  - "packages/sdk/src/entities/saved-views/namespace.ts"
  - "packages/sdk/src/entities/search/namespace.ts"
  - "packages/sdk/src/entities/search/options.ts"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/src/entities/workspace/namespace.ts"
  - "packages/sdk/src/utils/index.ts"
  - "packages/sdk/src/utils/pagination.ts"
  - "packages/sdk/tests/iterator-options.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk): cap iterators with maxItems and reject options they do not take

[#11138](https://github.com/macro-inc/macro/pull/11138), merged 2026-11-18.

## Symptom

Agent programs could pass unsupported limit options to SDK iterators, scan far more rows than intended and hit execution timeouts.

## Root cause

Unrecognized options were silently dropped and the public pagination helpers had no consistent total cap.

## Fix

Use the shared `iterate` helper in `packages/sdk/src/utils/pagination.ts` to reject unknown options and stop at `maxItems`. Keep supported page-size settings distinct from the total cap.

## How it was found

Execution observations reported dozens of unnecessary pages and, in one case, over a thousand detail requests.

## Prevention

Add public iterator option and request-count cases in `packages/sdk/tests/iterator-options.test.ts` and update channel namespace tests.

## Prior art

- [#10548](https://github.com/macro-inc/macro/pull/10548): Earlier SDK fix for rejecting unknown options and naming supported keys.
