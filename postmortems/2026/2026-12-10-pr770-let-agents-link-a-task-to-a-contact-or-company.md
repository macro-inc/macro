---
pr: 770
title: "fix(crm): let agents link a task to a contact or company"
date: 2026-12-10
area: "crm"
crates:
  - "sdk"
  - "sdk-mcp"
  - "docs"
paths:
  - "apps/docs/product/tasks.mdx"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/tasks.md"
  - "packages/sdk-mcp/src/__snapshots__/kinds.snapshot.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk-mcp/src/tools.test.ts"
  - "packages/sdk/src/entities/crm/namespace.ts"
  - "packages/sdk/src/entities/properties/namespace.test.ts"
  - "packages/sdk/src/entities/properties/namespace.ts"
  - "packages/sdk/src/entities/properties/property-definition.ts"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/tests/tasks.test.ts"
  - "postmortems/2026/2026-12-10-pr770-let-agents-link-a-task-to-a-contact-or-company.md"
severity: user-facing
source: written
---

# fix(crm): let agents link a task to a contact or company

[#770](https://github.com/macro-inc/macro-internal/pull/770).

## Symptom

Asked to link a task to a CRM contact, an agent created a custom `Contact` property on the task instead of using the built-in Contacts property. On dev it instead linked the task with an @mention. Either way the task's Companies and Contacts rows stayed empty, so CRM views and filters that read those properties missed it.

## Root cause

The SDK, which agents use in code mode and MCP, had no way to set a task's built-in Companies or Contacts property: `tasks.create` took no customer, `Task` had no setter, and the system property ids weren't exposed. The CRM `@agent` guidance told agents to create custom properties with `properties.create`, which accepted any name other than an exact built-in one. The app's look-alike note for names like `Contact` exists only in the Create property UI, which agents never see.

## Fix

`tasks.create({ customer })` and `task.setCustomer(record | null)` write both built-in properties the way the task composer's Customer / Contact pill does. A contact also sets its company and a company leaves Contacts empty; a lookup that found no record is refused. `properties.create` refuses the six look-alike names the app notes, and its error points the agent at `task.setCustomer` or a more specific name. The task, CRM and properties guidance leads with the rule.

## How it was found

A customer report that staff confirmed. It was reproduced on dev by asking Ask Macro to link a new task to a contact and reading the task's properties.

## Prevention

SDK tests assert the exact property values sent on create and on each `setCustomer` pick, plus the refusals for a failed lookup, a raw id and each look-alike name. All of them fail on the previous code. The sdk-mcp snapshots and grouped-tool test pin `Task.setCustomer` into the task write tool.

## Prior art

- #11562: the server refuses a property that reuses a built-in name exactly; look-alikes stayed allowed.
- #11544: tasks linked through a custom entity property show on a record's Tasks tab, and Create property notes look-alikes in the app only.
- #12555: Companies and Contacts rows on every task panel, written by the composer's pill, with no SDK counterpart.
- #14744: the missing CRM capability was added to the SDK and agent guidance, rather than relying on the UI.
- Lesson: guardrails that match only exact names, or that live only in the UI, don't reach agents; give agents the typed operation and refuse the substitute in the SDK.
