# github_core

The domain: models, ports and services. No I/O. Family guide: [`github`](../AGENTS.md).

## Map

- `models`: Domain models for the github crate.
- `ports`: Port definitions for the github domain.
- `service`: Github service implementation.
- `broker`: Broker envelope and publication for verified GitHub App deliveries.

## Boundaries

- Uses the owning PR, foreign-entity, access, and broker core contracts.
- The sync client port resolves task-comment URL bases per link; the core
  formats Markdown without reading deployment environment variables.
- Sync uses `notification_core` models and ingress directly with defaults
  disabled; those declarations are ungated and need no `ports` feature.
  PR payloads come from `github_pr_notification_types`.
- Sync uses `documents_core` models and the `DocumentService` port.

## Gotchas

- `InstallationTokenService::with_token_cache` reuses a token only for the same
  installation, repository and permissions, and checks the user's installation
  claim on every call, cache hit or not.
