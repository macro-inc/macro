# Firecracker computers

The **Firecracker computer alerts** Datadog dashboard is linked from each alert.
Monitors are defined in `infra/stacks/monitoring/monitors/firecracker.ts`,
once per environment: the `[PROD]` monitors notify GoAlert as below, and the
`[DEV]` copies (dashboard **Firecracker computer alerts (dev)**) stay in
Datadog and notify no one. The monitoring stack is deployed by hand. Creating a
monitor definition does not deploy it or install its telemetry producer.

Production inspection and intervention require explicit authorization for the
affected environment. The diagnostic and recovery commands below are for an
approved operator session; this document does not grant production access.

## Telemetry contract and activation

Install the host and fleet instrumentation before activating these monitors.
Each host's local Datadog agent must accept OTLP on port 4317 and use the same
hostname as the host agent's `host_name` and the fleet registration. The host unit supplies
`host.name` through `OTEL_RESOURCE_ATTRIBUTES`; the local collector uses the
same hostname for Datadog's `host` tag. A mismatched name separates host health from admission memory reports.
The service must export as `service:firecracker-host` with the correct `env`.

| Signal | Source | Initial alert |
| --- | --- | --- |
| Restore duration | `macro.firecracker.restore.duration`, span-derived distribution, nanoseconds | p95 above 1 s warning, 2 s critical, averaged over 10 minutes, per host and source |
| Create failures | `firecracker_host.operation.failures`, `operation:create`, excluding `error_code:golden_not_ready` | 1 warning, 3 critical attempts in 10 minutes |
| Agent unhealthy | `firecracker_host.ready`, 0/1 each minute | No healthy sample for 2 minutes; missing data after 5 minutes |
| Golden publication failure | `firecracker_host.golden.builds`, `outcome:failed` | Any in 10 minutes |
| Golden secret refusal | Same counter, `outcome:secret_refused` | Any in 10 minutes |
| Memory pressure | `computer.host.memory.used_ratio / computer.host.memory.high_watermark_ratio` | Average above 1 for 5 minutes |
| Hibernate / wake failures | `firecracker_host.operation.failures`, `operation:hibernate` or `operation:wake` | 1 warning, 3 critical attempts in 10 minutes |
| Unresolved drift | `firecracker_host.reconcile.drift` | Above zero throughout 5 minutes |
| Storage pool filling | `100 * firecracker_host.storage.used / (used + firecracker_host.storage.available)` | Average above 70 % warning, 85 % critical (team channel) over 15 minutes, per host; a second monitor pages above 95 % |

Agent health, memory pressure and secret refusals page. Other monitors notify
through GoAlert without paging. Thresholds are initial rollout guardrails, not
measured production service objectives; revisit after collecting a baseline.
Counters count failed attempts, so retries can represent one affected computer.
Failures recover when the rolling count falls below threshold; this does not
prove a successful operation. Sparse success traffic can leave p95 empty.

The restore metric is computed from all ingested successful
`firecracker_host.launch` spans with `source:golden` or `source:hibernation`;
percentiles are enabled explicitly. The stable snake_case source values come
from the host's `BootSource` Display implementation. Cold boots and failed
launches are excluded.
It measures preparation through vCPU resume, excluding admission queue wait,
guest restore, enrollment and macrod connection. Use the full trace to establish
when the computer became usable. Metrics start accumulating when their
definitions are deployed and do not backfill prior spans.

Before activation, verify a known host reports fresh readiness and memory
gauges under the same `host`, and exercise create, hibernate/wake and a refused
golden on an isolated test host. Confirm error counters and drift return to
normal after repair. Check an end-to-end trace is connected from the fleet HTTP
client through the host phases; metric graphs alone do not prove propagation.
Missing data on event counters or p95 is normal when idle. The readiness monitor
alerts when a previously seen host disappears; it cannot discover a host that
has never exported. Validate new hosts before admitting purchases. During
approved host retirement, mute that host's health group through the retirement
window, then verify the group has aged out.

### The Ubuntu dev host

The dev host `microvm-demo-1` runs Ubuntu, not the NixOS module, so its
telemetry is installed by hand to match the module's `services.datadog-agent`:

- The Datadog agent 7 package from `apt.datadoghq.com`, with
  `/etc/datadog-agent/datadog.yaml` setting `site: us5.datadoghq.com`,
  `hostname: microvm-demo-1`, `env: dev`, APM, and the OTLP gRPC receiver on
  `127.0.0.1:4317` for metrics and traces. Its API key is the AWS Secrets
  Manager secret `datadog-api-key`, also kept at
  `/var/lib/macro/datadog-api-key` (root, 0400).
- `conf.d/journald.d/conf.yaml` ships the `firecracker-host` and `alloy-fch`
  units' journals as `service:firecracker-host`; `dd-agent` is in
  `systemd-journal`.
- The drop-in `firecracker-host.service.d/telemetry.conf` sets
  `ENVIRONMENT=dev` (with `local` the agent exports nothing), `DD_ENV=dev`,
  `DD_SERVICE=firecracker-host`, `OTEL_EXPORTER_OTLP_ENDPOINT` and
  `OTEL_RESOURCE_ATTRIBUTES=host.name=microvm-demo-1`. Removing it and
  restarting `firecracker-host` (its VMs keep running) stops the export.

Check it with `datadog-agent status` (API key valid, OTLP collector running)
and `max:firecracker_host.ready{env:dev,service:firecracker-host} by {host}`.

## Host agent down

1. Scope the incident by `host` and `env`. Compare
   `computer.firecracker.reachable` from the control plane with host readiness.
   A host that runs guests may still have a dead agent or collector. Ask the
   fleet operator to turn the host's admitting off
   (`teammates_admin --env <env> hosts edit <host> --admitting false`); verify new purchases stop selecting it. Do not
   change backend identity or delete its registration.
2. On the affected host, inspect service state and bounded logs:

   ```sh
   systemctl status firecracker-host.service datadog-agent.service
   journalctl -u firecracker-host.service --since '-15 minutes' --no-pager
   journalctl -k --since '-15 minutes' --no-pager
   ```

   Check storage availability, cgroup memory, certificate validity and the
   collector's OTLP listener. Distinguish failed mTLS, an unreachable agent and
   missing telemetry before changing credentials.
3. Use an existing mTLS endpoint file on the operator machine. It contains
   `url`, `client_certificate`, `client_key` and `server_certificate` paths;
   keep keys out of shell arguments and incident messages:

   ```sh
   firecracker-host client --endpoint <endpoint.toml> host
   firecracker-host client --endpoint <endpoint.toml> list
   firecracker-host client --endpoint <endpoint.toml> get <computer-id>
   ```

   A host agent only the harness can reach (its firewall admits the harness's
   egress) is reachable through a harness task where the stack enables ECS
   Exec (`agent-harness-service:operator_exec`, on in dev): forward a local
   port to the agent with Session Manager's
   `AWS-StartPortForwardingSessionToRemoteHost` (target
   `ecs:<cluster>_<task id>_<service container's runtime id>`) and point the
   endpoint file's `url` at `https://127.0.0.1:<port>`, which the agent's
   certificate names.

4. After identifying the cause and obtaining approval for the intervention,
   repair it and restart only `firecracker-host.service` if necessary. The
   supported unit uses `KillMode=process`; its jailed VMs outlive the agent and
   startup reconciliation adopts them. Verify that unit setting before a
   restart. Never reboot the host as the first recovery step.
5. Verify readiness is 1, inventory matches the durable records, drift is zero
   and existing computers reconnect. Reopen admission only after checking live
   capacity. A green health monitor alone does not prove guest readiness.

## Golden refused

1. Keep the refused golden unpublished and the affected image out of new
   purchases. Leave already running computers alone. List goldens through the
   mTLS client and locate the failed image and shape's build trace:

   ```sh
   firecracker-host client --endpoint <endpoint.toml> goldens
   ```

2. For `outcome:secret_refused`, treat the artifact as restricted evidence.
   Record only image digest, shape, scan classification and opaque trace ID in
   the incident. Do not upload snapshot memory, enrollment documents, private
   keys, matched bytes or durable records to logs or tickets. Assess exposure
   and rotate implicated credentials through the security response process.
3. Trace `golden_build_queue`, `golden_build`, `golden_secret_scan`,
   `golden_seal` and `golden_publish`. For ordinary publication failure, check
   free space, permissions and filesystem health. For a scan refusal, rebuild
   from the reviewed, unenrolled image after removing the credential source.
   Never bypass the scan, copy a ready marker or reuse an enrolled snapshot.
4. Once the source issue is fixed, request the intended shape's build:

   ```sh
   firecracker-host client --endpoint <endpoint.toml> build-golden --image <image> --vcpus <count> --memory-mib <mib>
   ```

5. Verify the requested golden becomes ready, publication succeeds and a test
   clone enrolls with a fresh identity. A ready golden with the same key is
   reused; changing an image requires its new versioned key. Restore purchase
   eligibility only after these checks.

## Pool full of old goldens

Each golden is a few GiB of the host's pool, one per image and shape. The
harness's goldens prune (every 10 minutes, span `computer.goldens.prune`, one
`computer.goldens.prune_host` child per host) deletes a golden only when its
image is not a family's desired image, the release published before it, a
release published after it or the open image upgrade's, and the host reports
no clones (spare disk sets don't count; they go with the golden), no
computers on its image and shape and no build under way. A family with no
desired image, or whose desired or previous release is older than the newest
50 releases, keeps every golden of its image directory. The host checks again on every delete and answers
`goldenInUse` instead (`zfs destroy` without `-R`), so a refusal in the logs
(`the host kept a golden still in use`) is harmless. To see what holds a
golden, or to delete one by hand once nothing does:

```sh
firecracker-host client --endpoint <endpoint.toml> golden-usage
firecracker-host client --endpoint <endpoint.toml> delete-golden --image <image> --vcpus <count> --memory-mib <mib>
```

## Host out of memory

1. Close admission for the affected host through the fleet operator and check
   `computer.host.memory.report_age`. Compare the live report with
   host `MemAvailable`, `memory.total`, and `memory.guest_resident`; unknown or
   stale reports are not spare capacity. Inspect kernel OOM events with the
   bounded journal command above.
2. The alert compares live usage to the host's configured high watermark.
   `memory.peak` is a historical maximum and must not be used as the policy
   threshold. Check the low/high watermarks, hard ceiling and reserved memory
   before altering policy. Do not raise the ceiling to make the alert green.
3. Check that admission refuses more work and the overcommit controller
   hibernates eligible idle computers. Review
   `computer.overcommit.refusals` and `computer.overcommit.hibernations`, launch
   queue depth, storage free space and snapshot errors. An oversized wake burst
   can consume headroom before idle hibernation finishes.
4. If automatic relief cannot proceed, coordinate an approved interruption
   of a specific idle computer and use the supported lifecycle operation:

   ```sh
   firecracker-host client --endpoint <endpoint.toml> hibernate <computer-id>
   ```

   Verify its saved state is durable and the process exits before counting
   memory as reclaimed. Do not kill arbitrary guests, delete snapshots or
   perform pool-wide cleanup. If the host OOM-killed a VM, preserve its disks
   and inspect reconciliation before an approved restart; lost RAM cannot be
   recovered from the disk alone.
5. Keep admission closed until usage is below the configured low watermark,
   the report is fresh and drift is zero. Arrange evacuation or additional
   capacity through the infrastructure operator when pressure persists.

## Restore latency

Find `firecracker_fleet.create` or `firecracker_fleet.start` by opaque
`computer_id`, then its host request and `firecracker_host.launch` child.
Compare golden and hibernation sources separately. Inspect disk preparation,
`launch_queue`, `jail_prepare`, `jailer_spawn`, `snapshot_load`, `drives_patch`,
`mmds_put`, `resume`, `guest_connect` and `guest_restore`. Queueing points to
bounded launch concurrency or pressure; snapshot load and disk phases point to
storage, cold page cache or incompatible artifacts. Check CPU pressure and
concurrent golden builds before tuning concurrency. After repair, verify guest
connection and first useful work as well as the restore percentile.

## Create failures

Split `firecracker_host.operation.failures` by `error_code` on the affected host.
`golden_not_ready` is excluded from this alert because a missing golden triggers
an asynchronous build. Follow the golden procedure if builds repeatedly fail.
For `guest_unreachable`, check vsock and guest restore; for `no_network_slot`,
check inventory and admission; for `internal`, inspect storage, jailer and
network phases. Generation mismatches require checking the existing ownership,
not deleting the computer. Retry the existing computer through the control
plane after fixing the cause; creation is idempotent and a failed attempt may
already have durable disks and a stopped record. Do not create a replacement
identity or release a paid reservation solely to clear an alert.

## Hibernate and wake failures

Use `computer_id` to join the fleet and host traces. For hibernation inspect
snapshot creation, available storage and durable publication. For wake inspect
`source:hibernation`, snapshot compatibility, restored drives and guest
connectivity. Preserve rootfs, home, memory and vmstate together. Do not restore
a used computer from the unenrolled golden or delete saved RAM as an automatic
fallback: either can lose session state, and golden memory belongs to its own
fresh rootfs. Escalate any cold restart that discards RAM for explicit approval.
After repair, retry the supported start operation for the same identity and
verify guest connection and persisted files:

```sh
firecracker-host client --endpoint <endpoint.toml> start <computer-id>
```

## Reconcile drift

Compare `firecracker_host.reconcile.drift` with
`firecracker_host.reconcile.actions` by `action`. Actions count repaired drift;
the alert counts unresolved objects/errors. Locate the latest reconciliation
trace and correlate durable records with actual jailed process IDs, cgroups,
network slots, storage and hibernation state. Preserve the affected objects
until ownership is established. Never remove a jail or volume just because
one inventory request omitted it. Use approved repair for the specific object,
then verify a full reconciliation pass reports zero unresolved drift and
existing computers remain reachable.

## Storage pool filling

The computers' ZFS pool on the host is past 70 % (warning) or 85 % (critical,
to the team channel); above 95 % a second monitor pages, because a full pool
breaks every computer on the host;
ZFS slows well before it is full, and a full pool fails disk writes and
hibernation. Grow the host's Hyperdisk and the pool onto it, or delete goldens
no computer is cloned from (`firecracker-host client --endpoint
<endpoint.toml> goldens`). Never delete a computer's disks or saved state to
free space. Close admission on the host if it keeps climbing.

## Evacuate a host

Use the move API in `agent_harness_service` after the move implementation,
database migration and host move listeners are deployed in the approved
environment. There is no bulk drain endpoint: move computers individually and
verify each result before proceeding. Do not edit `host_id` directly or copy
files around the move operation.

1. Close source admission through the approved host administration path.
   Inventory every computer and reservation, destination capacity, images and
   disk usage. Both hosts must belong to the same control plane, use the
   supported ZFS storage and expose their agents' `[moves]` listener over
   the private WireGuard mesh. Provision this through
   `macro.firecrackerHost.moves`; use MTU 1380 on GCP paths. Confirm the
   target's reported `moveAddress` is reachable before moving data.
2. Obtain approval for a cold restart and choose an interruption window. The
   current tool moves rootfs, home and enrollment identity, **not RAM**: it
   discards hibernation and cold boots even between compatible hosts. Live
   processes and agent sessions end. It does not wait for macrod idleness or
   park prompts during cutover, so avoid active work and new prompts until
   verification completes. Keep both hosts available throughout the operation.
3. Start the move through the control plane driving both hosts, with that
   environment's `agent-harness-service` `ENVIRONMENT` and `TEAMMATES_OPERATOR_KEY`
   loaded from the approved secret source (never pasted into shell history
   or an incident report); the destination's id is in `teammates_admin
   hosts list`:

   ```sh
   teammates_admin --env <env> computers move <computer-id> --to-host <destination-host-id>
   ```

   It prints the move record, not a completed migration. A conflict refuses
   a same-host move, an already moving or still provisioning computer, a
   target without a move listener, or insufficient capacity; not found means
   the computer was not found; storage unavailability is unavailable, and
   other failures are internal and logged as errors. Read the
   refusal, check the current move history, and fix the prerequisite
   before retrying; do not launch a second move to clear an error.
4. Read progress the same way:

   ```sh
   teammates_admin --env <env> computers moves <computer-id>
   ```

   It lists moves newest first and omits move tickets. Track the specific
   returned move ID, stage, rounds and error. The operator advances work every five seconds. Failed steps keep
   their latest `error` and retry indefinitely on later passes; release is
   the terminal give-up condition. The same error across repeated reads
   indicates stalled progress requiring diagnosis, not manual guest startup.

   | Stage | Meaning and check |
   | --- | --- |
   | `seeding` | Copies while the guest runs; cuts over when a round is at most 128 MiB or after 12 rounds. Check copy progress and free storage. |
   | `cutting_over` | Stops/releases the source, sends the final incremental, adopts at the destination and atomically changes host ownership. Source fencing prevents two writers; the control plane holds conflicting effects and reconciliation. |
   | `verifying` | Waits for macrod to connect as the same running computer on the destination. A previously stopped computer commits without this connection check. |
   | `committed` | The move succeeded and the source's staged copy has been dropped. Confirm the computer's host, connectivity and persisted files before moving another computer. |
   | `rolling_back` | Destination verification exceeded two minutes after the host flip. The operator runs release/copy/adopt in reverse, including changes written on the destination. Keep both hosts and storage available. |
   | `rolled_back` | Ownership returned to the source. Verify connectivity and persisted data there, then diagnose the destination before retrying. |
   | `failed` | The computer was released during the move. Check the release lifecycle and cleanup rather than recreating the computer. |

5. Follow the move trace and each host's replication, release and adopt phases.
   Check shutdown was clean and the final disks durable; a forced stop gives
   only crash consistency. Verify the same identity reconnects and inspect
   representative persisted files. Check both hosts' readiness, unresolved
   drift and fresh memory reports. The two-minute verification is a macrod
   connection check, not a file-integrity or application-health guarantee.
   The source copy is removed automatically on commit; there is no extra
   operator-verification retention window. Preserve any separately approved
   backup before starting when that recovery window is required.
6. If progress or rollback stalls, keep source admission closed, preserve both
   sides and escalate to the runtime operator. The per-host mTLS client offers
   `expect-move`, `replicate`, `replication`, `release`, `adopt`, `move-holding`
   and `drop-staged` for directed recovery. These are lower-level operations,
   not a substitute for the control-plane workflow: inspect their current
   `--help`, move stage, ownership and staged storage before using them under
   an approved recovery plan. Never start both copies with the same macrod
   credential or drop the only recoverable dataset.

Automatic rollback needs the destination's latest writes to be readable. If
that host or its storage is lost, recovery from the source's final copy can
lose post-cutover writes; approve and record that recovery point explicitly.
After commit the source copy is gone: an ordinary reverse relocation is a new
move through the API, not an automatic rollback of the committed move.

Keep the host closed until every computer has a verified terminal move result
and reservations are accounted for. A `rolled_back` computer still occupies the
source, so that host cannot be retired. Host shutdown or deletion requires its
own explicit approval after inventory and storage checks.

## Re-hand a teammate its environment

An agent teammate gets its environment (`/var/lib/macrod/agent.env`) only
during its first start, and the guest keeps it across restarts, retries and
image upgrades. After a change to what enrollment writes (a new address or
override key), hand each running teammate its environment again:

```bash
doppler run --project agent-harness-service --config dev -- \
  cargo run -p teammates_admin -- --env dev \
  computers redeliver <computer id | macro|agent email>
```

It asks for the typed id unless `--yes`. The harness issues the environment
afresh for the running guest (the same enrollment generation) and hands it to
the guest daemon (`agent.deliver`), which rewrites `agent.env`; that restarts
the agent. The command prints whether the guest installed it and fails if not.

- The agent's previous API key keeps working until the agent reports online
  with the new one (`team_agents.agent_online`, field `retired_keys`), so a
  redelivery that never arrives leaves the agent's Macro access as it was.
  Its repository token is a single credential and is replaced at once: if the command says the environment
  was not handed over, run it again once macrod is back.
- A conflict means the computer can't take it now: not running, macrod not
  connected (hibernated computers wake on a prompt), a move, image upgrade
  or runtime update holds it, its agent's first start isn't over (that
  start hands the environment over itself), or another redelivery of it is
  under way (wait for it, up to three minutes when unanswered). Not found:
  no such computer or agent.
- Trace: `teammates.admin` (`area = computers`), then
  `computer.agent.redeliver` (`outcome`) on the harness, then
  `computer.agent.deliver` (`redelivery = true`, `delivered`) on the replica
  holding macrod's socket and the auth service's
  `team_agents.redeliver_enrollment`.

## Grow a host's storage pool

The pool `tank` takes the host's whole durable disk (`<host>-durable`,
`/dev/disk/by-id/google-<host>-durable` on a metal shape) with `autoexpand=on`, so it grows online
when the disk does: no restart, no detach, computers keep running. Growing the
disk and changing its performance both write production infrastructure and
need approval.

1. Change `firecracker-host:durableDisk.sizeGb` in the host's
   `infra/stacks/firecracker-host/Pulumi.<stack>.yaml` in a pull request.
   Merge it together with the resize, so `pulumi preview` shows no diff
   afterwards and a later `pulumi up` does not try to change the disk back
   (shrinking means replacing the disk, which its protection blocks).
2. Resize the disk (grow only; GCP refuses a smaller size):

   ```sh
   gcloud compute disks resize <host>-durable --size <GB> --zone <zone>
   ```

3. On the host, `lsblk /dev/disk/by-id/google-<host>-durable` shows the new size.
   ZFS sees it and, with `autoexpand=on`, rewrites its own partition table and
   grows the pool by itself. If `lsblk` still shows the old size, rescan the
   NVMe controller (`echo 1 | sudo tee /sys/class/nvme/<nvmeN>/rescan_controller`).
   If the pool has not grown after a minute, expand it by hand with the vdev
   name `zpool status tank` prints:

   ```sh
   sudo zpool online -e tank <vdev>
   ```

**Verify:** `zpool list tank` shows the new `SIZE` and more `FREE`;
`zpool status tank` is `ONLINE` with no errors; the agent stayed up and no
computer restarted. **Rollback:** none, a disk only grows; a pool cannot
shrink either, so size in steps.

Hyperdisk Balanced IOPS and throughput are provisioned apart from size and
also change online. Change `provisionedIops` / `provisionedThroughput` in the
same `Pulumi.<stack>.yaml` in the same way, and:

```sh
gcloud compute disks update <host>-durable --zone <zone> \
  --provisioned-iops <IOPS> --provisioned-throughput <MiB/s>
```

GCP limits how often a Hyperdisk's size and provisioned performance can
change (hours between changes; see its "Modify a Hyperdisk" page for the
current interval and the per-GiB limits), so make each change in one step.
