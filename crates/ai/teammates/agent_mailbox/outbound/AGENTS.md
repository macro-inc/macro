# agent_mailbox_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`agent_mailbox`](../AGENTS.md).

## Map

- `broker`: `mail.received` and the `mail.changed` hint on the `macro.agent_mail` Kafka topic.
- `computer_wake`: Waking an agent teammate's hibernated computer for received mail, through the agent harness service's wake rou…
- `deadsimple`: deadsimple.email over its REST API (`https://api.deadsimple.email/v1`).
- `pg`: Postgres storage for agent mailboxes, their send counts and queued sends, and the received-mail outbox.
- `rollout`: The agent teammates rollout for an agent's mailbox: its creator's `enable-agent-teammates`, read through `agen…
