# Data

Read when adding or changing how the web app fetches, caches, or writes server data, or when showing user emails, opening links, or naming task projects.

For the step-by-step task, read the [data and queries walkthrough](../walkthroughs/data-and-queries.md).

## Where data is fetched

- **DO** put shared server state in `src/lib/queries/<module>/` and feature-only queries in `src/features/<name>/queries/`; both count as the queries package.
- **DON'T** call a service client from UI code; only the queries package calls endpoints, so a component never re-fetches what a query already caches (FE-01).
- **DO** give every query module a `keys.ts` (FE-02): read [query keys](query-keys.md).

## Choose the read

Pick one default per data shape.

| Data | Use | Import |
| --- | --- | --- |
| REST endpoint | TanStack Query `useQuery` over a module-scope options factory (FE-38) | `@tanstack/solid-query` |
| GraphQL document | `createLiveQuery` | `@graphql-cache/solid/create-live-query` |
| Cursor-paginated GraphQL document | `createUrqlInfiniteQuery` | `@app/lib/urql-solid/create-urql-infinite-query` |
| Soup list (mixed entity lists) | `useSoupItemsQuery` | `@queries/soup/items` |
| One-shot Soup read (export, preview) | `fetchGraphqlSoupPage` or `fetchGraphqlSoupEntities` | `@queries/soup/graphql/fetch-page`, never the REST Soup endpoints |

- **DO** write options factories as described in [queries](queries.md).
- **DON'T** wrap GraphQL reads in TanStack Query; they have their own reactive reads and cache: read [GraphQL cache](graphql-cache.md).

## Results across the query boundary

- **DO** cross every `Result`-returning client call into a `queryFn` or `mutationFn` with `throwOnErr` from `@core/util/result`, so retry and auth logic can read the error codes (FE-37).
- **DON'T** throw a raw error from a `queryFn`.
- **DO** branch on a server error code with `thrownResultErrorHasCode`:

```ts
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';

function sessionRefused(error: unknown) {
  return (
    thrownResultErrorHasCode(error, 'UNAUTHORIZED') ||
    thrownResultErrorHasCode(error, 'FORBIDDEN')
  );
}
```

## Injected clients

A query module that takes its dependencies as arguments passes the client as `useQuery`'s second accessor:

```ts
const query = useQuery(
  () => pipelinesQueryOptions(deps, teamId()),
  () => deps.client
);
```

## AI model ids

- **DON'T** hardcode a `provider/model` id; the backend refuses models outside the user's plan (FE-57).
- **DO** pick from `@core/component/AI/constant` by plan: `FREE_DEFAULT_MODEL`, `defaultModelForPlan(hasPaidAccess)`, `modelsForPlan(hasPaidAccess)`.

## Identity, URLs, entities

- **DO** show or copy a user's email with `getShownEmail(id)` or `getShownEmailFor(id, email)` from `@core/user`.
- **DON'T** use `macroIdToEmail` or `idToEmail` for display; agent teammates have placeholder `.invalid` addresses.
- **DO** open links only through `openExternalUrl` from `@core/util/url`.
- **DO** check user-content URLs with `isAllowedLinkUrl` from `@macro-inc/lexical-core/utils/link-url` before rendering them as links.
- **DO** call task projects `initiative` / `INITIATIVE` in code and queries; `project` / `PROJECT` is the legacy Drive folder.
