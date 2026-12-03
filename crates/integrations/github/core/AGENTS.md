# github_core

## What it is

Part of `github` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Uses the owning PR, foreign-entity, access, and broker core contracts.
- The sync client port resolves task-comment URL bases per link; the core
  formats Markdown without reading deployment environment variables.
- Sync uses `notification_core` models and ingress directly with defaults
  disabled; those declarations are ungated and need no `ports` feature.
  PR payloads come from `github_pr_notification_types`.
- Sync uses `documents_core` models and the `DocumentService` port.
- Used by: the other layers of the family and callers that need its models or ports.

## Checks

- `cargo check -p github_core --all-features --tests`
