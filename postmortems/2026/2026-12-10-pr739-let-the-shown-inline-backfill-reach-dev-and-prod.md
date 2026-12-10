---
pr: 739
title: "fix(crm): let the shown-inline backfill reach dev and prod"
date: 2026-12-10
area: "crm"
crates:
  - "email_service"
paths:
  - "docs/runbooks/email-attachment-shown-inline-backfill.md"
  - "services/email_service/Cargo.toml"
  - "services/email_service/src/bin/backfill_shown_inline/inbound.rs"
  - "services/email_service/src/bin/backfill_shown_inline/inbound/test.rs"
  - "services/email_service/src/bin/backfill_shown_inline/main.rs"
  - "services/email_service/src/bin/backfill_shown_inline/outbound.rs"
  - "services/email_service/src/bin/backfill_shown_inline/outbound/test.rs"
severity: internal
source: written
---

# fix(crm): let the shown-inline backfill reach dev and prod

[#739](https://github.com/macro-inc/macro-internal/pull/739).

## Symptom

The shown-inline backfill from #603 panicked on its first dev or prod run
("Call CryptoProvider::install_default() before this point"). Before that, it
could not reach either primary from a dev machine at all: the connection
timed out.

## Root cause

Both rustls crypto backends are in `email_service`'s dependency graph, so
rustls cannot choose one, and the binary installed none before sqlx's TLS
handshake. Its tests and the local run use plain TCP, so nothing before a
real dev run opened TLS. Separately, the primaries accept connections only
from inside the VPC, and the CLI could only dial the RDS host directly.

## Fix

`main` installs the AWS-LC provider at start. `--tunnel-port` reaches the
primary through a local port forward while keeping the secret's hostname and
full certificate verification; the operator maps that hostname to loopback
for the one process with `bwrap`, and the run stops unless it resolves only
to loopback. The runbook gives the recipe for dev and prod.

## How it was found

Preparing the dev run of the backfill after #603 merged: the direct
connection timed out, and the first run through a port forward panicked.

## Prevention

The tunnel lets the backfill run against dev from a dev machine before prod,
so a TLS fault shows up on dev. Unit tests cover the tunnel's target (host,
port, full verification, secret bound to its deployment), the loopback
check and the confirmation text. No test opens TLS.

## Prior art

- [macro-inc/macro#5816](https://github.com/macro-inc/macro/pull/5816)
  (`postmortems/2026/2026-08-21-pr5816-install-the-tls-provider-before-dialing-the.md`):
  the same panic in a worker binary, fixed the same way.
- [macro-inc/macro#8958](https://github.com/macro-inc/macro/pull/8958)
  (`postmortems/2026/2026-10-28-pr8958-select-the-downstream-tls-crypto-provider.md`):
  the same provider ambiguity in sync-service.
