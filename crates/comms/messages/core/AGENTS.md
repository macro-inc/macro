# messages_core

The domain: models, ports and services. No direct adapter I/O. Family guide: [`messages`](../AGENTS.md).

## Map

- `agent_hops`: Agent-to-agent handoff counting for loop limits.
- `annotations`: Existing PDF annotation use cases and authorization.
- `api`: Common application boundary used by HTTP, agents, and channel adapters.
- `channel_message_search`: Channel message reads for search indexing and enrichment.
- `delivery`: Contextual notifications and permission-aware realtime delivery.
- `discussions`: A parent's live discussions with all of their replies.
- `effects`: Independent delivery of committed facts.
- `entity_mentions`: The port recording and deleting what an entity's content mentions.
- `events`: Transport-independent committed message facts.
- `historical`: Bounded historical writes, isolated from live message effects.
- `mentions`: Parent-independent mention identities.
- `models`: Shared message and thread models.
- `notification`: Notification audience and semantic policy.
- `ports`: Repository and delivery boundaries.
- `service`: Message authorization and use-case orchestration.

## Boundaries

  envelopes under `broker`; authorization and notification policy stay here.
- The local `notification` module is policy, not the external delivery adapter.
- Timeline selection uses `activity_core` shared types with defaults disabled;
  it adds no reads or transport feature.
