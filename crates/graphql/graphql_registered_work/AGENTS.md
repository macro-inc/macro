# graphql_registered_work

Status: legacy — inert stubs; do not extend. Remove after 2027-01-05.

Schema left by the removed registered work feature: `registeredWork` under the
viewer (resolved in `complete_graph`) is always empty and the
`registeredWorkUpdates` subscription never sends. They stay only so documents
from clients built before the removal still validate. Not Home's work feed
(`graphql_work_feed`).

## Removal

Delete this crate, the `registeredWork` field and the subscription root in
`complete_graph`, regenerate `static_assets/schema.graphql`, and run
`cargo x graphql-schema-compat` (`docs/guides/add-graphql-field.md` step 8).
