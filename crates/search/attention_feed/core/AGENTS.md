# attention_feed_core

The domain: models, ports and services. No I/O. Family guide: [`attention_feed`](../AGENTS.md).

## Map

- `acknowledge`: Completing, reading and restoring a viewer's attention.
- `keying`: Which candidate a notification belongs to, per keying.
- `live`: Batching realtime triggers into recomputes.
- `models`: Shared feed models: viewers, keys, tokens, candidates and acknowledgment.
- `ports`: Capabilities feeds need from the domains that own their data.
- `reader`: Paging and recomputing a feed's candidates with their notifications.
