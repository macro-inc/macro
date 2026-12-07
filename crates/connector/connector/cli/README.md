# connector-migrate

Moves Macro Connect's grants for one customer (Macro) into the connector
service's store, re-sealed with its `Vault`. Nothing is revoked. Plan:
design "Connect migration plan" §4.

## Run

Environment (Doppler / the task's secret, names as in code):

| Variable | What |
|---|---|
| `CONNECT_DATABASE_URL` | Connect's database: the final snapshot copy (`restore` stack). Opened read-only. |
| `CONNECTOR_DATABASE_URL` | The connector service's database. |
| `CONNECTOR_KMS_KEY_ID` | The key the connector vault seals under. |
| `CONNECTOR_SECRET_IDS` | The connector's Secrets Manager secret IDs, a JSON array, as the service reads them (provider clients, sealer keys). |
| `ENVIRONMENT` | Picks `ConnectorPublicUrl` and `ConnectorLegacyPublicUrl` (`service_urls`): the origins whose metadata documents a CIMD grant may name. |

The job's role needs `kms:Decrypt` on Connect's grant key (a temporary
key-policy statement conditioned on the encryption context; remove it after).

```sh
# Dry run: reads and decrypts every row, writes nothing, prints counts per
# app and outcome and every refused row's Connect ID.
connector-migrate --customer <Macro's Connect customer ID> \
  --client-secret-post-issuer https://id.superhuman.com

# The same with --apply (after freezing Connect) writes; it also applies the
# connector schema (MIGRATOR) first. Re-running is safe.
connector-migrate ... --apply
```

The report names the customer's CIMD partition when a migrated grant uses
it; add it to the service's `CONNECTOR_CIMD_PARTITIONS`.
`--client-secret-post-issuer`: DCR issuers
whose clients authenticate in the form body (Coda's lists only
`client_secret_post`); every other confidential DCR client uses Basic.

## Mapping

- User: `external_user_id` (`macro|<email>`) parsed as `MacroUserId`.
- Provider: `connector_defs::connect_app(app_id, tenant)`; `<app>:api` rows
  are their own connections, and Granola's `granola:api` key becomes a `Key`
  on `granola`.
- Credential: `Token` (access, refresh, expiry), `Key` for `api_key` rows.
  The row's `expires_at` is pulled forward to Connect's `refresh_by` for a
  refreshable grant, so the keep-alive sweep runs before it dies.
- Client (`StoredConnection.client`, exact): own apps must be the
  provider's current or a retired client in its secrets; CIMD IDs must be on
  the service's public or legacy origin at the shared path, or this customer's partition path for
  per-customer apps (Cloudflare, Klaviyo); DCR clients are carried from
  `oauth_clients` (current or replaced) into the registry.
- MCP config: `issuer` (Connect's), `server_url` and `resource` (Connect's
  server URL as `url::Url` writes it), plus `tenant_config` (Zendesk's
  `subdomain`). Status `active`/`needs_reauth` carries over.

## Refusals (reported, never written)

`unknown_app`, `bad_user`, `bad_status`, `no_grant`, `malformed_envelope`,
`undecryptable`, `bad_plaintext`, `unexpected_token_type`,
`client_kind_mismatch`, `customer_app_client`, `no_client_id`,
`unknown_client`, `client_secret_undecryptable`, `bad_issuer`,
`bad_server_url`, `missing_tenant`, `account_taken` (the user connected that
account in the new service already; theirs wins). KMS unavailable stops the
run; re-run it.

## Known gaps

- Jira (`jira:api`) rows have no `cloud_id` and every row has a placeholder
  label until an identify fills them; a reconnect gets identify's account ID,
  a second connection beside the migrated one.
- Slack bot tokens (App Home) and customer/tenant clients aren't migrated.
