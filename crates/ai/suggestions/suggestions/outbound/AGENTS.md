# suggestions_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`suggestions`](../AGENTS.md).

## Map

- `email_drafts`: A person's email drafts, as the email domain's repository keeps them.
- `pg_suggestion_repo`: PostgreSQL store for suggestions: the base `suggestion` row, one child row per kind, the items in `suggestion_…
- `reply_waits`: Who a reply suggestion's item waits on the person for: an email thread's newest message through the email doma…
- `suggestion_access`: Whether a person can open a suggestion's item, as the owning entity-access service decides it, and whether a p…
