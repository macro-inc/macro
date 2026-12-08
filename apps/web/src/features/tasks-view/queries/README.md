# Task queries

## Dependency enrichment

- Hydrate search dependency facts in stable 500-ID arrival-order batches.
- Refresh dependency batches after every service search refetch, including unchanged IDs.
- Apply canonical Status, Depends On, and Blocking assignments before filtering.
- Preserve unrelated properties and treat an authoritative cleared Status as incomplete.
- Keep search rows in service order when dependency enrichment fails.
- Report only primary search errors when dependency enrichment fails.
- Attach dependency hydration to `tasks.dependencies.search`.
- Read the non-suspending pending accessor for loading state.

Follow [property dependency presentation](../../property/README.md) for status badges and hover cards.
