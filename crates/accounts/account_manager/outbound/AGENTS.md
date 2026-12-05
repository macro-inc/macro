# account_manager_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`account_manager`](../AGENTS.md).

## Map

- `dm_delivery`: Posts account manager requests and approvals into the pair's DM.
- `pg_account_manager_repo`: PostgreSQL repository for `account_manager_grants`.
