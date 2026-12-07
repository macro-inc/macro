---
pr: 13938
title: "fix(infra): inject Datadog credentials through ECS secrets"
date: 2026-12-04
area: "infra"
crates:
  - "agent_session"
  - "resources"
  - "shared"
  - "agent-harness-service"
  - "authentication-service"
  - "calendar-service"
  - "cloud-storage-service"
  - "connection-gateway"
  - "contacts-service"
  - "convert-service"
  - "email-service"
  - "image-proxy-service"
  - "lexical-service"
  - "notification-service"
  - "search-freshness-probe"
  - "search-processing-service"
  - "static-file-service"
  - "unfurl-service"
  - "whatsapp-session-service"
paths:
  - "crates/ai/sessions/agent_session/AGENTS.md"
  - "docs/development/infrastructure.md"
  - "infra/package.json"
  - "infra/packages/resources/AGENTS.md"
  - "infra/packages/resources/src/index.ts"
  - "infra/packages/resources/src/resources/datadog.ts"
  - "infra/packages/shared/src/datadog.ts"
  - "infra/packages/shared/src/doppler_environment.ts"
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
  - "infra/stacks/authentication-service/service.ts"
  - "infra/stacks/calendar-service/service.ts"
  - "infra/stacks/cloud-storage-service/cloud-storage-service.ts"
  - "infra/stacks/cloud-storage-service/slack-import-worker.test.ts"
  - "infra/stacks/cloud-storage-service/slack-import-worker.ts"
  - "infra/stacks/connection-gateway/connection_gateway.ts"
  - "infra/stacks/contacts-service/service.ts"
  - "infra/stacks/convert-service/service.ts"
  - "infra/stacks/email-service/focus_worker.ts"
  - "infra/stacks/email-service/pubsub_workers.ts"
  - "infra/stacks/email-service/service.ts"
  - "infra/stacks/image-proxy-service/image-proxy-service.ts"
  - "infra/stacks/lexical-service/lexical-service.ts"
  - "infra/stacks/notification-service/service.ts"
  - "infra/stacks/search-freshness-probe/service.ts"
  - "infra/stacks/search-processing-service/service.ts"
  - "infra/stacks/static-file-service/static-file-service.ts"
  - "infra/stacks/unfurl-service/unfurl-service.ts"
  - "infra/stacks/whatsapp-session-service/service.ts"
  - "postmortems/2026/2026-12-04-pr13938-inject-datadog-ecs-secrets.md"
severity: internal
source: written
---

# fix(infra): inject Datadog credentials through ECS secrets

[#13938](https://github.com/macro-inc/macro/pull/13938), opened 2026-12-04.

## Symptom

ECS task definitions exposed the Datadog API key in sidecar environment values
and application FireLens options. Pulumi state and previews could expose it too.

## Root cause

The shared Datadog helper fetched a secret version and exported its resolved
`secretString`. Both telemetry sidecars and 19 service/worker log configurations
embedded that value. Execution roles only permitted application and Grafana
secrets, so changing the references alone would have prevented task startup.

## Fix

Look up only the existing secret's metadata when a consumer requests it, so
importing shared helpers does not require Datadog access. Pass its ARN through
ECS container `secrets` and FireLens `secretOptions`, and add that ARN to the execution role's
scoped secret-read policy. Preserve the Lambda extension's existing ARN export.
Historical task revisions and state still require a separate rotation decision;
initial migration previews may show old plaintext values being removed.

## How it was found

A deployment preview exposed the value. Repository inspection found the shared
lookup and every FireLens consumer using it.

## Prevention

Extend the worker's Pulumi resource tests to reject resolved key values, require
runtime injection for both sidecars and FireLens, and verify the execution
role's scoped grant. Also reject Datadog lookups when importing shared ECS
helpers without constructing a consumer. Run them in both dev and prod
configurations, alongside the existing Lambda retention tests.

## Prior art

- [#3796](https://github.com/macro-inc/macro/pull/3796): ECS secret injection
  requires secret-read permission on the task execution role.
- [#7620](https://github.com/macro-inc/macro/pull/7620): Worker secret injection
  also uses `DopplerEcsEnvironment`; workers need the same permission coverage.
- [#211](https://github.com/macro-inc/macro/pull/211): Keep Datadog settings
  shared and migrate all consumers together.
