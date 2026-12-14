# ip_extractor

## What it is

Extracts the client IP in Axum and centralizes precedence for forwarding headers and connection metadata.

## Start here

- [src/lib.rs](src/lib.rs)

## Checks

- `just rust-test -p ip_extractor`

## Gotchas

- A request with more than one `X-Forwarded-For` line is refused
  (`MultipleForwardedFor`, 400): which line the load balancer extended is not
  certain, so no address in it can be trusted. A caller that must count such
  a request instead extracts `Result<ClientIp, ClientIpError>`.
