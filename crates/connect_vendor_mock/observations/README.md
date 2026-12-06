# Vendor observations

What each live app's vendor actually does, recorded so the mocks in
`crates/connect_vendor_mock/profiles/` imitate it instead of guessing.

- `metadata.json`: the unauthenticated MCP `initialize` status and challenge,
  the protected-resource metadata (RFC 9728) and the authorization-server
  metadata (RFC 8414), fetched from the vendor's public endpoints.
- `token_error.json`: the vendor's answer to one refresh-token request with an
  unknown client and token. No credentials were sent.
- `docs.json`: facts from the vendor's own documentation, with the URLs read.

Recorded 2026-11-10. `connect/tooling/calibrate.sh` records them again, politely: one
request of each kind per vendor, never a fuzzed one. Real vendors are never
fuzzed; fuzzing runs against the mocks.
