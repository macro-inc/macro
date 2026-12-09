# graphql_common

Cross-domain GraphQL conventions for every `graphql_*` adapter and
`complete_graph`: request context (`GraphqlRequestParts`), the two auth checks
resolvers call first (`require_authenticated_user`, `require_authorized_user`),
filter and id input parsing, and shared entity, owner and property types, so
two adapters never define incompatible shapes for one concept.

## Gotchas

- Property DATE bounds stay nullable RFC3339 strings, normalized to UTC; an
  open `dateRange` means present and an outer `not` means absent.
- `CALL_RECORD` property filters translate to their canonical scope;
  reference-only `CONTACT` values stay unsupported filter targets.
- `ExternalChat` (`EXTERNAL_CHAT`) is a canonical GraphQL entity type; its Soup
  registration is still deferred.
- Build `GraphqlSoupEntityType` only with `try_new`, which is `None` outside
  Soup; never fall back to another Soup type. `OUTSIDE_SOUP` exists only for
  the deprecated notification `entityType` and is rejected as input.
