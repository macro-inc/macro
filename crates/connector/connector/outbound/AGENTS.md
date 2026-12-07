# connector_outbound

I/O adapters for the outbound ports (phase 1). Family guide: [`connector`](../AGENTS.md).

## Transport

`transport::ReqwestTransport` (config `TransportConfig`, `Default` is
production's) is the service's only way out to the internet.

- Refused before sending, as `Error::Invalid`: any scheme but https, a URL
  with credentials, an IP-literal host, and internal names (`localhost`,
  `*.local`, `*.internal`, `*.home.arpa`, `*.lan`, `*.localdomain`, single
  labels).
- Named hosts resolve through `transport/resolver.rs` (hickory, the system's
  DNS, names made absolute so search domains never apply). One non-public
  address in an answer refuses the whole name, also `Error::Invalid`. The
  address policy is `egress_guard`'s; extend it there, not here.
- No redirects, no system proxy, no automatic decompression. The workspace
  hack turns reqwest's `gzip` on for every crate, so `client_builder` turns
  each decoder off; the tests prove `Content-Encoding` and bytes pass through.
- Method, headers and body go out as given; the client adds only `Host`,
  `Content-Length`, and `User-Agent` / `Accept: */*` when missing. No trace
  headers: these requests go to third parties.
- `send` buffers up to `max_buffered_body` (over it is `Error::Invalid`, never
  a cut body) within `send_timeout`; `stream` returns at the response head
  and has only the idle `read_timeout`. Connect, DNS and timeout failures are
  `Error::Unavailable`.
- One span per request (`connector.transport.send` / `.stream`): method,
  host, status. Never log headers, paths, queries or bodies (credentials);
  reqwest errors are logged and boxed `without_url()`.
- HTTP/1.1 only: the workspace's reqwest has no `http2` feature.

## Checks

- `cargo test -p connector_outbound` (the transport tests run the testkit's
  `Transport` contract against a local TLS server; the test client resolves
  `vendor.example.com` to it and trusts only the dev CA in
  `infra/local/certs`)
