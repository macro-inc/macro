# github_pr_notification_types

## Scope

- Owns GitHub pull request notification payloads, their event tags, and their
  title and body formatting.
- GitHub Core selects recipients and sends through Notification Core.
  Model Notifications re-exports these declarations and dispatches stored
  events.

## Boundaries

- Depends on `notification_core` for the notification traits.
- Used by `github_core` and `model_notifications`.

## Checks

- `just rust-test -p model_notifications --lib github_` exercises the legacy wire
  tags, stored events, and rendering through the re-exports.
- `just rust-test -p github_core --no-default-features --features sync --lib`
  exercises recipient selection and notification delivery requests.
