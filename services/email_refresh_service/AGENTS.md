# email_refresh_handler

Hourly Lambda that re-subscribes a slice of Gmail inboxes to push, queues grant
health probes, and schedules deletion of unused, inactive and ownerless links.
It only enqueues `LinkManagerMessage`s, all as `LinkManagerSender::Sweep`, so
they go to `email_service`'s maintenance queue (`LinkMaintenanceQueue`) and
never delay a person's removal.

## Checks

- `cargo nextest run -p email_refresh_handler --all-features -j 8`

## Gotchas

- Preserve the independent clock reads, concurrent refresh and health work, and
  the fresh production/hour-5 deletion gate.
- Deletion reads both groups first, then sends unused before inactive IDs.
- Query and send failures are logged and swallowed; the Lambda returns success.
- Keep signed casts, SQL hash expressions, result order and strict age cutoffs
  unchanged.
- The ownerless sweep runs every hour in every environment, at most 100 links
  per run, and logs `ownerless_links`. Account deletion's own `DeleteUser` is
  not retried (FusionAuth never redelivers `user.delete.complete`) and only
  finds links whose credentials the deleted account held. Its predicate relies
  on every live link's owner being a "User" row; a promoted shared mailbox's
  row is deleted only after its link. Keep it that way for any new owner kind.
