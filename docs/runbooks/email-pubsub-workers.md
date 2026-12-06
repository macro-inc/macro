# Email pub/sub workers

Runbook for alerts on `email-service-pubsub-workers` in
`cloud-storage-cluster-prod` (`infra/stacks/email-service/pubsub_workers.ts`),
which run Gmail and Outlook sync.

## Capacity

Grafana rule `email-pubsub-workers-capacity` pages: Container Insights
`RunningTaskCount` averaged under half of `DesiredTaskCount` over five
minutes. Normally every desired task runs. It resolves once the five-minute
average is back to 90%. A deployment that fails outright also sends the ECS
deployment failure alarm.

- Look at stopped tasks (ECS console → the service → Tasks → Stopped) for the
  stop reason. `OutOfMemoryError: Container killed due to memory usage` within
  minutes of start is the November 20 crash loop.
- Check the service's events for placement failures (no capacity, image pull
  errors) and whether a deployment is rolling.
- Check the latest deploy of email-service: a crash loop that starts with a
  deploy is fixed by rolling back to the previous task definition.
- Levers: roll back; raise the task memory in the stack if the work grew; scale
  down a backfill that is driving the memory.
