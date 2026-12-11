# Email service infrastructure

Owns the email API, pub/sub consumers, focus worker, scheduled handlers, queues, attachment
storage and Redis; runtime code is `services/email_service`. See the
[infrastructure guide](../../../docs/development/infrastructure.md) and the
[Pulumi](../../../.agents/rules/infra/pulumi.md) and
[configuration](../../../.agents/rules/config-and-service-urls.md) rules.

## Worker capacity

- `pubsub_workers_desired_count`, `_min_capacity` and `_max_capacity` in each
  `Pulumi.<stack>.yaml` set ECS tasks: positive integers with min <= desired <= max.
  Change desired count and autoscaling bounds together.
- Production is pinned to 8 tasks for backfill recovery (dev: desired 1, bounds 1–2).
  Lower it after recovery: nothing expires or scales down when the queue empties.
- Deploys apply config but don't refresh Pulumi state, so manual ECS changes persist while
  Pulumi sees no diff; refresh state before reconciling out-of-band drift.
- Per-task `BACKFILL_QUEUE_WORKERS` comes from Doppler via `APP_SECRETS_JSON` (24 × 8 tasks
  = 192 at steady state; rolling deploys overlap). The legacy `backfill_queue_workers`
  Pulumi key is not wired into the task.
- These tasks also consume the inbox sync and Gmail operation queues: task count scales
  their consumers and database pools too.

## Queues

- `email-service-crm-population`: high-throughput FIFO grouped by mailbox, so one CRM
  population per mailbox at a time. Each back-off hides the message and costs a receive,
  so the redrive limit of 100 catches only a message that never settles. The 10 s delivery
  delay lets a backfilled thread commit before its contacts are read. A message in
  back-off stays at its group's head, so the 6 h oldest-message alarm can fire for one
  stuck mailbox. Deploy the queue before any `pubsub_workers` release that sends to it.
- `email-service-refresh` (link manager, interactive) and `email-service-link-maintenance`:
  300 s visibility, one consumer per task, created in the update that ships their
  consumers. The refresh handler sends only to maintenance but keeps send rights on both,
  so a handler released before the split still works mid-rollout.

## Attachment CloudFront

- `s3-cloudfront-distribution.ts` aliases `email-attachments[-dev].macro.com`
  (`MACRO_SUBDOMAIN_CERT`) with wildcard CORS (`ResponseHeadersPolicy`), so Tauri's
  `platformFetch` fetches signed URLs in its existing `https://*.macro.com` scope with no
  native release.
- Every behavior runs the shared `FILE_HOST_RESPONSE_FUNCTION`: only passive media inline.
- After deploying the alias, set Doppler `EMAIL_SERVICE_CLOUDFRONT_DISTRIBUTION_URL`
  (`email-service`) to `https://email-attachments[-dev].macro.com` (no trailing slash) and
  roll the ECS tasks so `APP_SECRETS_JSON` picks it up.

## Checks

- From the repository root: `bun run --cwd infra check` and `just check`.
