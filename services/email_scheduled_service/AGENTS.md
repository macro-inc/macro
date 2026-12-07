# email_scheduled_handler

Every-minute Lambda that finds due delivery and reconciliation work and
terminal deferred message deletions, then publishes a `ScheduledPubsubMessage`
for `email_service`'s scheduled worker (`src/pubsub/scheduled`). Worker claims
provide fencing and idempotency; this only publishes wakeups.

## Gotchas

- #6617 reverted a "replay historical sends" change and #6580 fixed a send
  stranded by a failed enqueue: read those commits before changing the
  fetch/publish ordering (`git log -- services/email_scheduled_service`).
