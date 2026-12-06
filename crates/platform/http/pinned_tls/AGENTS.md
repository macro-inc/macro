# pinned_tls

mTLS between the Macro computers control plane and each Firecracker host
agent, both with self-signed certificates. `client_config` trusts exactly one
pinned agent certificate; `server_config` accepts only pinned control-plane
certificates.

## Gotchas

- Byte equality with a pinned certificate is the whole trust decision; never
  add name or chain checks, and never fall back to system roots.
