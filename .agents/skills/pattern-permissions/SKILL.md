---
name: pattern-permissions
description: "How a backend request is authenticated and authorized here — MacroAuthorizationExtractor policies for who is calling, entity access extractors and EntityAccessReceipt for what they may touch, and where grants are written. Load before adding a route, tool, GraphQL resolver, or listener that acts on an entity, before changing sharing or access levels, and when reviewing authorization."
---

# Permissions pattern

Two separate questions, two crates:

| Question | Crate | Gives you |
| --- | --- | --- |
| Who is calling? (user, bot, internal service, harness, user API key) | `macro_authorization` | `MacroAuthorizationExtractor<Auth, Policy>` → a typed principal |
| May they do this to that entity? | `entity_access` | an access extractor or `generate_entity_access_receipt` → `EntityAccessReceipt<Level>` |

Writing grants is a third owner: `entity_access_management` (project
membership and moves) over `entity_access_db_utils`; team roles are
`roles_and_permissions`. Nothing else writes `entity_access` (CS-27).

## Role model

`crates/integrations/github_pull_requests`: `get_github_pull_request_handler` in
`inbound/src/axum_router.rs` authenticates with a narrow policy, takes the
entity's access extractor, and passes the receipt to the domain. For a tool,
copy `crates/comms/channels/inbound/src/toolset.rs`.

Don't copy: handlers that take a raw entity id plus a user id and check access
by hand.

## How we do it

1. **Authenticate at the edge** with the narrowest policy from the table in
   `crates/platform/auth/macro_authorization/inbound/src/lib.rs`: `UserOnly`, `UserOrInternal`,
   `InternalOnly`, `UserOrBot`, … Use `AccountHolderOrInternal` for a route that
   mints a lasting credential, changes sign-in, or deletes the account.
2. **Authorize by receipt.** Every route keyed by an entity id takes that
   entity's extractor from `crates/entities/access/entity_access/inbound/src/axum_extractors/`
   (`DocumentAccessExtractor`, `ChannelAccessLevelExtractor`,
   `ForeignEntityAccessLevelExtractor`, …) at the minimum level the use case
   needs: `ViewAccessLevel`, `EditAccessLevel`, `OwnerAccessLevel`, or a team
   role. Tools, listeners, and resolvers without an extractor call
   `EntityAccessService::generate_entity_access_receipt::<Level>(…)`.
3. **Pass the receipt inward.** The domain method takes
   `EntityAccessReceipt<Level>`, not a raw id plus a user id, so it cannot be
   called unchecked. Policy finer than the level (owner-only sharing inside an
   edit) is decided in the domain service from the receipt and returned as a
   typed error; inbound maps that error to 401/403/404.

Copy `get_github_pull_request_handler` in
`crates/integrations/github_pull_requests/inbound/src/axum_router.rs` (route) and
`crates/comms/channels/inbound/src/toolset.rs` (tool).

```rust
// Inbound: extract, forward.
pub async fn edit_document_handler<T: DocumentService, Svc: EntityAccessService>(
    access: DocumentAccessExtractor<EditAccessLevel, Svc>,
    State(state): State<DocumentRouterState<T, Svc>>,
    Json(args): Json<EditDocumentServiceArgs>,
) -> Result<Json<EditDocumentResponse>, DocumentError> {
    state.service.edit_document(access.entity_access_receipt, args).await?;
    Ok(Json(EditDocumentResponse::success()))
}

// Domain: policy beyond the minimum level.
if let EntityPermission::AccessLevel { access_level } = receipt.entity_permission() {
    if args.share_permission.is_some() && *access_level != AccessLevel::Owner {
        return Err(DocumentError::Unauthorized);
    }
}
```

## Never in an ordinary handler, tool, or listener

- `if user_id != owner_id`, `if access_level < Edit`, role or team checks.
- `get_access_level(…)` / `can_edit(…)` followed by an allow/deny branch.
- Filtering results or hiding fields by permission.
- A repository call for the protected action.

Extractors whose job is minting the receipt are the exception.

## Rules

- [`rust/security.md`](../../rules/rust/security.md): stateless grant endpoints
  (CS-36), narrowly scoped downstream tokens (CS-37), secrets as KMS ciphertext
  (CS-72).
- [CODING.md](../../../CODING.md): a new gate applies at every entry point and
  sibling handler; new routes copy their sibling's access check.
- A feature flag is never an authorization check
  ([`pattern-feature-flags`](../pattern-feature-flags/SKILL.md)).

## Gotchas

- `DocumentAccessExtractor` and handlers reading `Extension<DocumentBasic>`
  need `ensure_document_exists_middleware` on the route, or every call is a 500
  ([add-http-endpoint §2](../../../docs/guides/add-http-endpoint.md#2-route-and-handler-required)).
- Distinguish "doesn't exist yet" from "refused": a read racing its own create
  (replica lag) must not be reported as permanent no-access.
- A new entity kind needs an `AccessRepository` method, and, if its users are
  exactly its grants, an entry in `GRANT_AUDIENCE_KINDS`
  ([entity_access](../../../crates/entities/access/entity_access/AGENTS.md)).
- `cargo run -p entity_access_outbound --bin explain_access --features explain_binary`
  explains one user's access to one entity.

## Test

Unit-test allow and deny at the domain service with fake receipts and ports
(`crates/entities/access/entity_access/inbound/src/axum_extractors/test_support.rs` has a fake
service). Every authorization change updates regression tests for both
directions.
