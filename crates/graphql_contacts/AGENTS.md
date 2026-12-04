# graphql_contacts

## What it is

The GraphQL inbound adapter for the viewer's personal contact directory:
bounded, enriched pages under `GraphqlUser`. These are not CRM contacts.

## Start here

- `src/user_query.rs`: contact objects, validated page arguments, opaque
  cursors.
- `src/reads.rs`: composition over the contacts domain ports
  (`ContactDirectory`, `PeopleNamingService`).
- `src/test.rs`: bounds, continuation, error and authenticated-viewer
  contracts.

## Scope

- Owns: GraphQL shapes, argument and cursor conversion, transport error codes.
- Not here: graph membership, name enrichment and queries → `crates/contacts`.

## Boundaries

- Used by: `complete_graph` and the DSS composition root.

## Checks

- `cargo test -p graphql_contacts`
- `cargo test -p complete_graph --lib contacts`
- After shape changes, regenerate `static_assets/schema.graphql` and the web
  GraphQL types (`docs/guides/add-graphql-field.md`).

## Gotchas

- Build the query only from the authenticated root viewer, never a user
  argument.
- `GraphqlContact.id` identifies the viewer/person pair; `userId` the target.
  Viewer-specific names never merge into public profiles or `GraphqlUser`.
- `GraphqlContact.lists` (opaque keys) always resolves from the list-aware
  tables, whichever store `contacts-list-reads` chose the ids from.
- Only a null continuation proves exhaustion: search budgets can leave empty
  pages. Reset cursors for a new query; pages are id-ordered, not ranked.
- `contactsByUserIds` and `contactsByEmails` take target ids or addresses,
  cap input at 500, keep request order, and return nothing for empty input.
- `contacts(matching: ...)` needs a nonempty `search` and keeps the
  four-batch work budget; ship additive schema before clients select it.
- `contactsNamedBy` is the ranked whole-directory naming read (at most 50, no
  continuation); oversize text or a limit under 1 is `BAD_USER_INPUT`.
- No query strings, cursors, names or email-based user ids in tracing fields.

## Related

- `crates/contacts/AGENTS.md`
