# Connector client keys

Macro signs its client assertions and DPoP proofs to the connector service
(macro-inc/connect) with a KMS key per service (agent harness and document
storage each name theirs in `CONNECTOR_SIGNING_KMS_KEY_ID`). The connector
does not pin those keys: it reads them from Macro's `jwks_uri`,
`GET /connectors/jwks.json` on the agent harness
(`https://document-cognition-dev.macro.com/connectors/jwks.json` for
`macro-dev`, `https://document-cognition.macro.com/connectors/jwks.json` for
`macro-prod`), and keeps what it read for 10 minutes.

## What is published

`CONNECTOR_CLIENT_JWKS_KMS_KEY_IDS` (agent harness, Doppler) lists every key
allowed to sign as Macro's client, comma-separated, by id or ARN: each
service's current signing key, plus any key being rotated in or out. At
startup the harness reads each key's public half (`kms:GetPublicKey`; the
task role's grant is stack config `connector_client_jwks_kms_key_arns` in
`infra/stacks/agent-harness-service`) and serves them as EC P-256 JWKs with
`kid` = the bare key id, exactly as the signer names it. A listed key it
can't read stops the harness from starting. Without the setting the route
answers 404 (local stacks pin their key in the connector's local config
instead).

Each service, when `CONNECTOR_CLIENT_ID` is set, signs one real login to the
connector at startup and logs an error naming its `kid` if the connector
refuses it: a key missing from the published set shows at deploy.

## Rotating a key

1. Create the new KMS key (ECC_NIST_P256, SIGN_VERIFY), let the service's
   task role sign with it and read its public half.
2. Add its id to `CONNECTOR_CLIENT_JWKS_KMS_KEY_IDS` (and its ARN to
   `connector_client_jwks_kms_key_arns`) and deploy the harness. The set now
   has the old and the new key.
3. After the connector's cache (10 minutes), switch the service's
   `CONNECTOR_SIGNING_KMS_KEY_ID` to the new key and deploy it. Check the
   startup login succeeded.
4. After another 10 minutes, remove the old id from the published list and
   deploy the harness again.

## The connector's own keys

The events the connector pushes (`POST /connectors/events`) are verified
against the keys it publishes at `{connector API origin}/jwks.json`, fetched,
never pinned (`connector_client::keys`): kept for its `Cache-Control`
max-age (1 minute to 1 hour, 10 minutes without one), refetched early for an
unknown `kid` at most once a minute, the last good set served for up to 24
hours while fetches fail, and an event refused (so the connector retries it)
when no good set is held. Nothing in Macro changes when the connector
rotates.
