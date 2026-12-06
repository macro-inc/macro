# Guides

End-to-end walkthroughs for common changes. Each lists every place the change
touches, in order, with the existing code to copy.

| Adding | Guide or skill |
| --- | --- |
| A deployable service, worker, or Pulumi stack | [new-service.md](new-service.md) |
| A Firecracker host (GCP or Hetzner) | [firecracker-host-provisioning.md](firecracker-host-provisioning.md) |
| A new entity type (document, channel, form, ...) | [add-entity.md](add-entity.md) |
| A web block (file viewer or entity editor) | [add-block.md](add-block.md) |
| An HTTP endpoint, domain to web client | [add-http-endpoint.md](add-http-endpoint.md) |
| A GraphQL field, query, mutation, or subscription | [add-graphql-field.md](add-graphql-field.md) |
| A notification kind | [add-notification-kind.md](add-notification-kind.md) |
| A Kafka topic, event, or consumer | [add-kafka-event.md](add-kafka-event.md) |
| GitHub App webhook subscriptions and permissions | [GitHub registration guide](../../crates/integrations/github/README.md) |
| A bot that searches and posts to channels through the SDK | [bots.md](bots.md) |
| An SQS queue, worker, or scheduled job | [`pattern-queues`](../../.agents/skills/pattern-queues/SKILL.md) and [`pattern-background-jobs`](../../.agents/skills/pattern-background-jobs/SKILL.md) skills |
| A MacroDB table, column, or query | [database guide](../development/database.md), [`pattern-sqlx` skill](../../.agents/skills/pattern-sqlx/SKILL.md) |
| An AI tool | [`pattern-ai-tool` skill](../../.agents/skills/pattern-ai-tool/SKILL.md) |
| A backend endpoint to the TypeScript SDK | [`add-sdk-endpoint` skill](../../.agents/skills/add-sdk-endpoint/SKILL.md) |
| A feature flag (web or backend) | [`pattern-feature-flags` skill](../../.agents/skills/pattern-feature-flags/SKILL.md) |
| A view's feature tour | [`add-tour` skill](../../.agents/skills/add-tour/SKILL.md) |
| Interface translations of new menu text | [`update-translations` skill](../../.agents/skills/update-translations/SKILL.md) |
| Collaborative markdown on a feature | [`pattern-collab-surface` skill](../../.agents/skills/pattern-collab-surface/SKILL.md) |
| A feature on shared database storage | [`pattern-database` skill](../../.agents/skills/pattern-database/SKILL.md) |
| Reusable task/project blueprints and date defaults | [task-templates.md](task-templates.md), [project-templates.md](project-templates.md) |

For the single agent backend and retirement of its former ECS services, see
[Consolidate agent services](consolidate-agent-services.md).
