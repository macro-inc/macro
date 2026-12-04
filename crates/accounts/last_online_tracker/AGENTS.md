# last_online_tracker

Each user's last-seen timestamp in Redis, written off the hot path by a background worker
(`LastOnlineWorker`), for `notification`'s presence and notification decisions. Uses its
own `redis` client, not `macro_redis`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- `RecordOnDrop::drop` uses `try_send` and only logs on failure: a full channel silently
  drops the update. This is intentional (best effort, off the hot path); don't turn it
  into a blocking send.
