# Disposable import measurements

`benchmark.rs` is an ignored test that drives the real repository and OpenBao
adapters. It measures 25 items and 300 items (12 sequential batches), with every
fifth item enrolling TOTP. Each configuration runs three times, with the order
of 1, 2, 4, 8 and 16 item futures varied between repetitions. Each run starts
with a fresh provider cache, so the authentication span counts cold logins.
One logical import keeps the destination-folder population fixed throughout the
sweep; source keys are unique across configurations.

Use an isolated OpenBao container configured with the raft, seal and redacted
audit settings in `infra/local/openbao`. The disposable Docker fixture in
`test_persistence.py` shows the setup. Use the `json-file` Docker logging driver
with bounded rotation: journald rate limiting can discard audit records during
the sweep. Never point this test at a live vault or start a full application
stack for it.

Start a dedicated local PostgreSQL instance for this run, with its own volume
and a loopback port other than 5432. Verify the container ID and published
port before creating the `macrodb_pwconc` database. Create the schema with the
current checkout's migrations. Use synthetic credentials, a literal loopback
IP and an explicit port in the URL. Export `PWCONC_DATABASE_URL` in a private
environment file and bind `DATABASE_URL` **inside** Nix to that same URL before
any SQLx command:

```sh
nix develop --command bash -c '
  export DATABASE_URL="${PWCONC_DATABASE_URL:?set the verified disposable database URL}"
  sqlx database create
  sqlx migrate run --source crates/macro_db/macro_db_client/migrations
'
```

Provide the disposable container's loopback address, synthetic signing/public
key file paths, and bootstrap token through the existing
`PASSWORDS_TEST_OPENBAO_*` and `BAO_TOKEN` environment variables. Keep the token
in a private fixture file and never print it. The benchmark provisions only its
synthetic team. It prints that team's opaque ID; set `PWCONC_TEAM` to reuse the
same fixture on another run against the same scratch database.

Start `docker logs --follow` for that container before the test and save its
redacted audit output to a private file. Run a dedicated local OTLP gRPC
collector and set `PWCONC_OTLP_ENDPOINT` to its loopback HTTP base URL. Use
explicit non-default loopback ports for both the collector and OpenBao
(avoid 4317 and 8200). Confirm the bindings belong to this run before starting
the benchmark.

```sh
nice -n 19 ionice -c3 nix develop --command bash -c '
  export DATABASE_URL="${PWCONC_DATABASE_URL:?set the verified disposable database URL}"
  export CARGO_BUILD_JOBS=2 TMPDIR=/home/wolf/tmp PWCONC_MODE=after
  unset SQLX_OFFLINE
  just rust-test -p passwords_outbound import_performance -- --ignored --nocapture --test-threads=1
' > /private/fixture/bench.log 2>&1

python3 crates/passwords/passwords/outbound/src/postgres/import/test/summarize.py \
  --runs /private/fixture/bench.log --audit /private/fixture/audit.log
```

The summary requires every expected request/response audit pair. Provider
latency is OpenBao's audit request-to-response time; wall time includes client
and database work too. The fully warmed pool is drained and eagerly returned between configurations.
Acquisition/return hooks count checked-out connections (including pending return
work); the output also retains the raw `size - num_idle` maximum and an occupancy
histogram sampled at acquisitions. The raw snapshot can include connections in
pool handoff/maintenance. Acquire wait comes from SQLx's acquisition event. Lease spans measure guard
lifetime through awaited release. Inspect the printed trace IDs in Tempo:
`passwords.import.item` spans must parent directly to their batch and overlap
up to the effective concurrency. Batch results must all be `created`.

For a before/after comparison, run the original sequential item loop with the
same token cache, fixture, tracing and logging. The N=1 configuration in the
sweep is an additional control that isolates concurrency from the change to
one batch lease. Retain fixture data until the results are reviewed, then
stop and remove only the resources owned by this benchmark run.
