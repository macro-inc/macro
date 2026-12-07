---
name: pattern-connected-accounts
description: "How a user's connection to an outside account is held here — apps and MCP servers through the connectors crate (sources, the counted connection, FakeConnectors), and per-owner OAuth grants or API keys in their own store, encrypted with KMS, refreshed under an owner lock, with rotated tokens persisted before use. Load before adding an app or MCP source, an OAuth sign-in or callback, a token or API-key store, a refresh flow, or a disconnect."
---

# Connected-accounts pattern

A connected account is a user's standing grant to act in an outside system:
an OAuth grant (access + refresh token), or an API key they paste.

There are two homes for one:
- **Apps and MCP servers that agents, imports or syncs use** belong to
  `connectors`. It alone knows the sources (native MCP OAuth, the GitHub
  link, Pipedream, Macro Connect) and which connection counts for an app.
  Consumers ask its three services (`McpConnectionsService`,
  `ApiConnectionsService`, `ConnectionManagementService`) and never see a
  token. See [its AGENTS.md](../../../crates/integrations/connectors/AGENTS.md).
- **A credential a Macro runtime holds for one owner** (Codex, Cursor) gets
  its own small store crate: KMS-encrypted, refreshed under a row lock.

This skill covers holding, refreshing and removing the credential. Calling
the provider's API with it is
[pattern-external-provider](../pattern-external-provider/SKILL.md).

## Role model

`crates/ai/cloud_agents/codex_connection`, for a per-owner OAuth store. It is the model
because it is small and has every part:
- `fresh` refreshes 60 s before expiry while holding the owner's row
  (`SELECT … FOR UPDATE`), so two replicas never spend one refresh token;
- it checks the refreshed grant is the same account (`AccountChanged`);
- it commits the rotated token *before* any downstream call can fail;
- it stores the state as a KMS envelope bound to the owner
  (`outbound/cipher.rs`);
- its `ConnectionError` variants never carry credentials or provider bodies.

For an API key (no refresh), copy `cursor_api_key`. For an app agents use,
don't build a store: add a `Source` to `connectors` (its Recipes).

Anti-examples:
- `connectors`' native source keeps MCP credentials under one static AES key
  (`outbound/native/models/aes_key.rs`), not KMS. It is legacy until a
  re-encryption migration moves it onto `macro_kms` (see
  [pattern-encrypted-db](../pattern-encrypted-db/SKILL.md) Gotchas).
- Refresh-token grants are hand-written again in `fusionauth`,
  `codex_cloud_agents` and `email_service`'s backfill binaries. Not built: a
  shared token crate. Until there is one, keep each refresh behind one port,
  as `codex_connection` does.

## How we do it

- **Which home.** If an agent, import, sync or the sandbox proxy uses it, it
  is a `connectors` source. Add it in this order: a `SourceKind`, a column in
  `core/src/resolve.rs`'s rule table with tests first, then
  `outbound/src/composition.rs`.
  Consumers get a new method on one of the three traits, never a path to a
  source.
- **Sign-in.** OAuth state is one-time, in Redis, apart from the row.
  Callbacks are fixed public paths (`connectors/inbound/src/callbacks.rs`).
  Redirect URIs and provider hosts are typed URLs
  ([pattern-typed-urls](../pattern-typed-urls/SKILL.md),
  [pattern-config](../pattern-config/SKILL.md)).
- **Storage.** Ciphertext only, with an encryption context naming the owner
  so a copied row won't decrypt (CS-72). Plaintext lives in a redacting,
  zeroizing type (`Secret`) and is used at once.
- **Refresh.** Lock the owner's row, refresh when within a margin of expiry,
  validate, check the account id, persist, then use. Providers that rotate
  refresh tokens (Linear and others) invalidate the old one at once.
  `connectors`' `PersistingCredentialStore` writes rmcp's lazy refreshes
  through for that reason.
- **Status.** A dead grant (no refresh token, refresh refused, account
  inactive) is a typed "needs reauth" state shown to the user, never an
  error loop.
- **Disconnect.** Delete the row and revoke upstream where the provider
  allows it. Where it doesn't, the UI says the grant still exists at the
  provider. Agent teammates' connections go with
  `ConnectionManagementService::remove_all`.
- **Web.** Connection state is read and changed only through
  `lib/queries/connectors/` (`useConnectors`).

## Rules

- CS-72 in [`rust/security.md`](../../rules/rust/security.md): KMS
  ciphertext, owner-bound context, redacting types, no logging or caching of
  plaintext.
- ast-grep `rust-macro-connect-flag-in-policy`,
  `ts-connection-state-through-connectors-queries` (and its `tsx-` twin).
- [Observability](../../rules/observability.md): spans carry user and
  connection ids, never tokens, codes or emails.
- [Config and service URLs](../../rules/config-and-service-urls.md): client
  secrets in Doppler, provider hosts as typed URLs with an emulator override.

## Gotchas

- `codex_connection` holds the row lock across the provider's refresh call.
  Give that call a timeout, or a hung provider blocks the owner.
- Every call to a user-added MCP server (transport, discovery, registration,
  refresh) goes through `connectors`' `McpHttp`, which refuses non-public
  addresses at connect time.
- `pipedream_mcp_connections` is keyed `(user_id, app_slug)` across both
  hosted providers. Completing one replaces and revokes the other.
- A migration that changes `mcp_overlays` changes which source counts for an
  app as soon as it runs.
- Never sign in to or register OAuth clients on production to test; ask first.

## Test

Domain: the refresh policy against a fake provider (expired, rotated,
account changed, refused) and a fake repository
([pattern-testing](../pattern-testing/SKILL.md)). Storage: a round trip and an
old-writes/new-reads fixture on a migrated MacroDB (`cargo test -p
'codex_connection_*'`, `SQLX_OFFLINE` unset). Consumers of `connectors` test
against `FakeConnectors` (feature `test-fakes`), never a hand-written store.
End to end, connect against an emulator (`gmail_emulator`,
`outlook_emulator`) on the local stack.
