# xtask_local_telemetry

Local build timings, on by default, for `just run_local`, `just stack` and
`cargo x build-services`: each run, step, build and health wait becomes one Loki
line (`service_name="local-telemetry"`) and a Tempo span, mirroring CI's
`ci-telemetry` events. `xtask_local/src/local/telemetry.rs` decides what to
record; this crate buffers and sends it, and with `services = true` decides
whether local stacks' own telemetry is forwarded (`grafana_forwarder.rs` runs
the containers). What is sent and opting out:
[running locally](../../../../docs/development/running-locally.md).

## Gotchas

- Off (opted out, or provisioning failed within the hour) means
  `Recorder::start` returns `None` before creating anything; keep every new
  path behind it, so opted-out runs make no file, no request and no Doppler call.
- Never block the caller on the network or Doppler: `record` only appends to
  the file, provisioning runs on the sender thread, and `finish` waits at most
  the bound it is given. Nothing on the sender thread prints.
- Provisioning never replaces a settings file the user wrote: it links the new
  file into place only if none exists, and replaces only a `provisioned = true`
  file still holding the exact config whose token got a 401/403, once per
  process.
- The token command writes into a hidden 0600 `.local-telemetry.toml.<id>.token`
  beside the settings, which the next run reads. It is killed after 15 s; a
  stale empty one counts as a failed fetch (an hour of backoff).
- A buffer file is deleted only after a 2xx or a 4xx other than 401/403. Bodies
  and times must stay identical across resends (Loki dedupes on them); old
  lines are clamped to 30 minutes as in CI.
- The token lives only in Doppler `observability/lcl`, the settings file
  (0600), the `Authorization` header and, with `services = true`, the
  forwarder's token file (0600 in a 0700 directory, mounted read-only): never
  in env, the `local` Doppler project, a compose file, errors or logs. Errors
  carry error classes, never response bodies or parser source lines.
- Only `service_name` and `deployment_environment` index the stream; other
  fields are structured metadata, so group quantiles with an explicit
  `by (...)` (`infra/stacks/observability/README.md`).
- A run's trace id is its `run_id` and span ids derive from it, so resends make
  the same spans. A span key (`Event::span`) is unique within its run;
  `Event::under` names a parent by that key.
- `src/otlp.rs` copies CI's `ci_telemetry_collect.ts` OTLP JSON. Panels live in
  the observability stack's `local-report.json` and `local-dashboard.nix`.
