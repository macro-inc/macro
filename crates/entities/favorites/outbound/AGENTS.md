# favorites_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`favorites`](../AGENTS.md).

## Map

- `merge`: Favorites follow a merged entity to the one that stays, inside the merging domain's transaction.
- `pg_favorites_repo`: PostgreSQL implementation of the `FavoritesRepo` port.
- `removal`: Favorites of an entity deleted for good, inside the deleting domain's transaction.
