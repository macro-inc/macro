# openbao provisioning

Passwords team provisioning for OpenBao, shared by the local stack, the hosted
dev vault and the scoped provisioner. `bootstrap_root` sets up root-level
pieces once; `provision_team` sets up each team namespace and its
`macro-lifecycle` role, and never deletes or replaces secret values.
`provision.py` is the hosted entrypoint (fixed origin, TLS checked against
its name, optional loopback tunnel via `--connect`);
`../local/openbao/bootstrap.py` is the local one.

## Gotchas

- Each entrypoint owns its origin guard. Never relax the local loopback guard
  to reach a hosted vault, and never give `openbao_provisioning.py` an address
  of its own.
- Never print request or response bodies, tokens, JWTs or values; errors carry
  only the method, path and status.
- Hosted runs read the root token from `BAO_TOKEN` (Doppler `openbao/dev`),
  never argv. Issuer and public key come from the document storage service's
  Doppler values, so they match what it signs with.
- `overwrite=False` stays create-only: a healthy team gets zero writes, and
  anything that differs raises `Incompatible` untouched. Write the lifecycle
  role before the namespace, so every namespace can be erased. Teams from the
  earlier per-team script keep their own role (`user_claim=sub`, policy
  `passwords-lifecycle-<team>`) and count as ready.
- `crates/passwords/passwords/outbound/src/vault_setup/openbao.rs` ports `provision_team`
  to Rust for the document storage service: change the two together and keep
  what it sends inside `render_provisioner_policy`'s pins. It signs
  provisioner JWTs with DSS's KMS ES256 key and issuer, so bootstrap with
  `provisioner_algorithms=["ES256"]` (`--provisioner-alg ES256`).
- The provisioner policy pins every parameter. OpenBao 2.7.2 matches a list
  only against a whole allowed list (pin `[["a", "b"]]`) and never matches
  JSON numbers (send `"100"`, `"-1"`). A key or issuer change re-renders it.
- Concurrent writes to one path can fail with 500 `transaction commit failed`,
  and a racing namespace POST with 400 `being created or deleted`; both
  re-read and verify. A POST to an existing namespace returns 200 (an update).

## Checks

- `python3 -m unittest discover -s infra/openbao -p 'test_*.py'` (with a
  disposable OpenBao 2.7.2 it also runs the provisioner fixture tests).
- `python3 -m unittest discover -s infra/local/openbao -p 'test_*.py'`, plus
  the opt-in lifecycle check in `../local/openbao/README.md`.
