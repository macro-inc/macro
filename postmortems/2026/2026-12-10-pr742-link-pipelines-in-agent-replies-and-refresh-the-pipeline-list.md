---
pr: 742
title: "fix(crm): link pipelines in agent replies and refresh the pipeline list"
date: 2026-12-10
area: "crm"
crates:
  - "apps/docs"
  - "apps/web"
  - "docs"
  - "packages/sdk"
  - "packages/sdk-mcp"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/queries/has-pipelines.test.ts"
  - "apps/web/src/features/crm/queries/pipeline-write-refresh.test.tsx"
  - "apps/web/src/features/crm/queries/pipelines.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/documents.md"
  - "packages/sdk-mcp/src/__snapshots__/kinds.snapshot.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/src/entities/crm/contact.ts"
  - "packages/sdk/src/entities/crm/namespace.ts"
  - "packages/sdk/src/entities/crm/pipeline-entry.ts"
  - "packages/sdk/src/entities/crm/pipeline.ts"
  - "packages/sdk/tests/pipeline-entries.test.ts"
  - "packages/sdk/tests/pipelines-create.test.ts"
severity: user-facing
source: written
---

# fix(crm): link pipelines in agent replies and refresh the pipeline list

[#742](https://github.com/macro-inc/macro-internal/pull/742).

## Symptom

An agent set up a CRM pipeline through code mode and replied without a link
or a word on where the pipeline lives. People looked for it on a company's
page, which lists only entries that track that company. A pipeline created
outside the open tab also stayed missing from the Customers sidebar after
reopening Customers.

## Root cause

`CrmPipeline` had no `webUrl()`, `toMention()` or `url` in `toJSON()`, unlike
the document, database and task handles, so a code-mode result had nothing to
link and the CRM guide never asked for one. The Customers view read the
pipeline list with the app's default five-minute `staleTime`, while only the
navigation gate on the same query read it again on mount and focus.

## Fix

The pipeline handle gains `webUrl()`, `toMention()` (the existing pipeline
mention tag, which never shares) and `url` in `toJSON()`; a pipeline entry
gains a link to its record on the pipeline. The CRM `@agent` guide tells the
agent to point to a pipeline it created, renamed or shared. Every reader of
the pipeline list now uses the gate's freshness: stale at once, read again
when the app comes back into view.

## How it was found

A user report of a team losing time looking for a pipeline an agent made,
reproduced on dev: the agent's reply had no link, and the sidebar lacked a
pipeline created while Customers was closed.

## Prevention

`pipelines-create.test.ts` and `pipeline-entries.test.ts` fail without the
pipeline and entry links and the mention tag. `has-pipelines.test.ts` fails
when reopening Customers does not read the list again.

## Prior art

- macro-inc/macro#10767: a handle's `webUrl()` must carry the full location and the web
  route must honour it; the pipeline and entry URLs follow the existing
  Customers routes.
- macro-inc/macro#13355: the pipeline list's read time drives the revoke landing; any
  server read counts, so extra mount reads keep it correct.
- #601: a CRM query kept an answer under a `staleTime` while nothing listened
  for changes; reading again on mount fixed it, as here.
