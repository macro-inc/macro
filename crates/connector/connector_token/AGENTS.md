# connector_token

The connector token: the short-lived, audience-bound ES256 JWT a Macro
service presents to the connector service to act for one Macro user (design
D4). Minting (`Claims::issue`, `mint` over a `Signer`), verifying
(`Verifier`), and local key generation (`generate_keypair`). Family guide:
[`connector`](../connector/AGENTS.md).

## Gotchas

- Never verify a Macro session or API token here, and never accept one: the
  verifier takes only `ES256` with a configured `kid`, the configured `iss`
  and `aud`, and a lifetime of at most `MAX_LIFETIME_SECS` (300 s).
- A `Signer` returns the raw 64-byte `r || s` JWS signature. KMS `Sign`
  (`ECDSA_SHA_256`) returns DER: convert with `der_signature_to_raw`.
- Rotate by adding the new public key (new `kid`) to every verifier first,
  then switching the signer, then removing the old key.
- Error messages never quote the token, a key or a claim value.

## Checks

- `cargo test -p connector_token`
