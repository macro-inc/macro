# Agent teammates on production

How to bring agent teammates up on production: one Firecracker host, the
harness's fleet keys, a staged image with its goldens, staff-only access, and
a smoke test. Each step ends with a **Verify** line; do not start the next
step until it holds.

Related: [launch checklist](teammates-prod-launch.md) (the order across
teammates, Passwords and mail),
[Firecracker rollout](firecracker-computers-rollout.md),
[host provisioning](../guides/firecracker-host-provisioning.md),
[Firecracker runbook](firecracker-computers.md),
[computer setup traces](computer-setup-traces.md),
[overcommit](computer-overcommit.md),
[agent teammates design](../design/agent-teammates.md),
[Macro computers](../architecture/macro-computers.md).

## Rules

- A step marked **Needs approval** changes production: a deploy, a Pulumi
  stack, a NixOS install, a Doppler write, a database write or a flag change.
  Get explicit approval for that step and environment first. An approval for
  dev never covers production.
- Everything else is read-only. Read production Doppler by key name only
  (`doppler secrets --only-names`); never print a production value.
- Record every cloud resource created in the project's resource log.

## 0. Check where production is

1. Find the release on production and what it contains:

   ```sh
   gh release list --limit 3
   git merge-base --is-ancestor <commit> <release tag> && echo contained
   ```

   The release must contain #13270 (an unknown `agent.json` key no longer
   stops a start), #13273 (staging builds goldens; the harness's goldens
   pass) and the change that lets the image rollout target production
   (section 4).
   **Verify:** each required commit prints `contained`.
2. Confirm the harness has no fleet. In Datadog logs:
   `service:agent-harness-service env:prod "no computer fleet attached"`.
   **Verify:** one warning per task start since the last deploy.
3. List the harness's and authentication service's computer keys by name:

   ```sh
   doppler secrets --project agent-harness-service --config prd --only-names | grep COMPUTERS_
   doppler secrets --project authentication-service --config prd --only-names | grep COMPUTERS_
   ```

   **Verify:** you know which keys of section 3 are missing.
4. Read the computer rows on the production read replica:

   ```sql
   SELECT id, name, admitting, endpoint IS NOT NULL AS connected,
          total_vcpus, total_memory_mib, memory_reported_at
   FROM hosted_runtime_host;
   SELECT count(*) FROM team_agents;
   ```

   and the computers (`teammates_admin --env prod computers list`, none yet
   on a new fleet).

   **Verify:** no host row named like the new host exists yet.
5. Check the flags in PostHog: `enable-agent-teammates` (should already cover
   staff) and `enable-macro-computers` (should be off).
   **Verify:** you know each flag's current targeting.
6. Check the dependencies the smoke test needs: production OpenBao is set up
   for Passwords (password save fails without it), and the agent mailbox
   provider has room for one more mailbox (`teammates_admin --env prod mail list`,
   `tooling/teammates_admin/AGENTS.md`).
   **Verify:** either ready, or you have decided to skip that smoke check.

## 1. The production host

The stack is `infra/stacks/firecracker-host`, stack `prod`
(`Pulumi.prod.yaml`): host `firecracker-prod-1`, `c3-highcpu-192-metal`
(`hostKind: metal`) in `us-east4-c`, a 4000 GB Hyperdisk Balanced durable
disk (40000 IOPS, 1200 MiB/s), subnet `10.203.0.0/24`.

**Security exception.** This section serves the agent API on the host's
public address to the harness's NAT addresses, as dev does. The audit
accepted that for dev only (finding S-17,
[audit](../design/firecracker-computers-security-audit.md)); production hosts
are meant to sit behind the WireGuard tunnel (`tunnelGatewaySources` and the
module's `tunnel`), whose gateway stack does not exist yet. Get the exception
approved explicitly, or build the gateway first and follow the tunnel path in
the provisioning guide instead. mTLS pins both ends either way.

### 1.1 Find the harness's egress addresses

The harness runs in the private subnets of `vpc-0c7510191d4fc9263`
(`infra/packages/vpc`), the same VPC for dev and production, so its outbound
traffic leaves through that VPC's NAT gateways. Dev's
`controlPlaneSources` (`35.171.97.195/32`) is one of them. List the NAT
public addresses of the three private subnets (read-only):

```sh
for subnet in subnet-03c3753c5342f434e subnet-0e2530cd19536fe10 subnet-0306dce66c915072a; do
  aws ec2 describe-route-tables --region us-east-1 \
    --filters Name=association.subnet-id,Values=$subnet \
    --query 'RouteTables[].Routes[?NatGatewayId].NatGatewayId' --output text
done | tr '\t' '\n' | sort -u | xargs aws ec2 describe-nat-gateways --region us-east-1 \
  --query 'NatGateways[].NatGatewayAddresses[].PublicIp' --output text --nat-gateway-ids
```

Use every address printed: a task in any subnet must reach the host. A
subnet without an explicit association uses the VPC's main route table and
prints nothing: read that table too
(`--filters Name=vpc-id,Values=vpc-0c7510191d4fc9263 Name=association.main,Values=true`).
Because dev and production share these addresses, the firewall cannot tell
them apart; the pinned client certificate is what admits only production.
**Verify:** one or more public IPv4 addresses, one of them dev's.

### 1.2 Make the control plane's client certificate

The host trusts a control plane only by its exact client certificate. Make a
production one; never reuse dev's. On a trusted machine, in an empty
directory you delete afterwards:

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-384 -nodes -days 3650 \
  -subj "/CN=control-plane-prod" -addext "extendedKeyUsage=clientAuth" \
  -keyout control-plane-prod.key -out control-plane-prod.crt
```

- `control-plane-prod.crt` (public) goes in the host's NixOS configuration
  (`clientCertificates`) and in Doppler as `COMPUTERS_FIRECRACKER_CLIENT_CERT`.
- `control-plane-prod.key` goes only in Doppler as
  `COMPUTERS_FIRECRACKER_CLIENT_KEY` (section 3). Delete the file once it is
  stored.

The host makes its own half at first boot (`firecracker-host-certificate`
service): `/var/lib/firecracker-host-tls/server.crt`, which the control plane
pins from the host row (section 2). Its key never leaves the host.
**Verify:** `openssl x509 -in control-plane-prod.crt -noout -ext extendedKeyUsage`
prints `TLS Web Client Authentication`.

### 1.3 The stack and the host's NixOS configuration

Already in the repository; check them against 1.1 and 1.2 before 1.4:

- `Pulumi.prod.yaml` sets `firecracker-host:controlPlaneSources` to the
  addresses from 1.1, each as `/32`, and `firecracker-host:internalAddress`
  (`10.203.0.2`), the NIC's reserved internal address.
- `nix/hosts/_nixos/firecracker-prod-1.nix`, wired in `nix/hosts.nix` as
  `nixosConfigurations.firecracker-prod-1` (with the disko module and the
  `package` option), as the
  [provisioning guide](../guides/firecracker-host-provisioning.md) describes:
  `networking.hostName = "firecracker-prod-1"`, its own `networking.hostId`,
  the disko layout (both disks by their `nvme-eui.*` links; `tank` on the
  whole durable disk with `autoexpand=on`, so the pool grows
  online with the disk:
  [Grow a host's storage pool](firecracker-computers.md#grow-a-hosts-storage-pool)),
  and in `macro.firecrackerHost`:
  `listenAddress` = `internalAddress` from the stack, `apiSources` = the
  addresses from 1.1, no `tunnel`,
  `clientCertificates = [ ./certs/control-plane-prod.crt ]` (the public half
  from 1.2), `storage.goldenRootDiskGib` equal to `ROOT_DISK_GIB`, the
  Datadog key file, and `environment = "prod"` (the option is an enum of
  `local`, `dev` and `prod`, the values `macro_env::Environment` parses and
  the monitors' `env` tag).

If 1.1 prints a different set of addresses, or 1.2 is redone, change both
files (and the committed certificate) in one pull request first.

From `infra/`: `bun run check` and `bunx biome check stacks/firecracker-host`.
**Verify:** CI passes; `nix eval .#nixosConfigurations.firecracker-prod-1.config.networking.hostName`
prints `"firecracker-prod-1"`.

### 1.4 Create the host — **Needs approval**

From `infra/stacks/firecracker-host`:

```sh
export GOOGLE_OAUTH_ACCESS_TOKEN=$(gcloud auth print-access-token)
pulumi stack select prod
pulumi preview --stack prod --diff
pulumi up --stack prod          # only with approval
pulumi stack output externalAddress
pulumi stack output internalAddress
```

The durable disk is `protect`ed and the instance has deletion protection.
**Verify:** the preview creates the service account, network, subnet, the
`iap-ssh` and `agent-api` firewall rules, the static external and internal
addresses, the disk and the instance (internal address `10.203.0.2`), and
the two IAM members (`logWriter`, `metricWriter`), and changes nothing else.

### 1.5 Install NixOS — **Needs approval**

The disko layout names the disks by their `/dev/disk/by-id/nvme-eui.*` links:
on a metal shape Hyperdisk is NVMe, and the installer lacks GCE's udev rules,
so it has no `google-*` links (the installed system has
`google-<disk name>`). Run the kexec phase alone first (`--phases kexec`,
same arguments) and check `ls -l /dev/disk/by-id` and `lsblk -d -o NAME,SIZE`
in the installer show the layout's two EUIs as the 100 GB boot disk and the
durable disk; if not, stop and change the layout before formatting anything.
The installer's root takes the SSH keys in the login user's
`~/.ssh/authorized_keys`, which OS Login leaves empty: add your key there
on the Ubuntu image before the kexec phase, or the installer is unreachable
(recover with `gcloud compute instances reset`, which boots Ubuntu again). If the first boot's
`zfs-import-tank` refuses the pool as in use by another system (the
installer's host id), run `zpool import -f tank` once.

nixos-anywhere runs disko, which formats the durable disk: run it once, on a
host that holds no computers. With no tunnel there is no WireGuard key:

```sh
extra=$(mktemp -d)
install -Dm0600 <datadog key file> "$extra/var/lib/macro/datadog-api-key"
# Only with alloy.enable:
install -Dm0600 <metrics password file> "$extra/var/lib/macro/metrics-remote-write-password"
chmod 0700 "$extra/var/lib/macro"
nixos-anywhere --flake .#firecracker-prod-1 --extra-files "$extra" \
  --ssh-option "ProxyCommand=gcloud compute start-iap-tunnel firecracker-prod-1 22 --listen-on-stdin --zone us-east4-c" \
  root@firecracker-prod-1
rm -rf "$extra"
```

**Verify:** over IAP, `systemctl status firecracker-host.service
firecracker-host-health.timer datadog-agent.service` shows all active, and
`journalctl -u firecracker-host --since -10min` shows no ZFS or block-cloning
refusal.

## 2. Register the host with the production harness

Nothing registers a Firecracker host by itself. The harness drives every
`hosted_runtime_host` row that has an `endpoint` and a
`server_certificate_pem` (`HostFleets`); its reconcile pass (every 60 s)
then asks the host for its hardware, refreshes the row's capacity and
heartbeat, and refuses a host that answers with another name. Register the
row through the control plane, closed to purchases
([`teammates_admin hosts`](teammates-admin.md#hosts), under the
`agent-harness-service` `prd` config).

1. Read the host's certificate over IAP into `server.crt`:
   `cat /var/lib/firecracker-host-tls/server.crt`.
2. **Needs approval** (production write):

   ```bash
   teammates_admin --env prod hosts register firecracker-prod-1 \
     --endpoint https://<externalAddress>:8444 --certificate server.crt
   ```

   The name must equal the host's `networking.hostName`. The host is
   registered not admitting, and every overcommit setting takes its measured
   default ([overcommit](computer-overcommit.md)); `max_concurrent_starts`
   is 1 (8 measured best: `hosts edit firecracker-prod-1
   --max-concurrent-starts 8`).
3. This takes effect once the harness has its fleet keys (section 3).

**Verify** (after section 3, within two minutes of the harness starting):
`teammates_admin --env prod hosts list` shows the host's vCPUs and memory as the
machine's, both unit counts above zero, and a memory report under 30 s old. Datadog logs
`service:agent-harness-service env:prod host:firecracker-prod-1` show no
`computer host unavailable`.

## 3. Harness and authentication service configuration

The harness reads these keys only at startup, so every change needs a
redeploy (3.3). Keys go in Doppler only (CS-14 to CS-18 in the
[config rule](../../.agents/rules/config-and-service-urls.md)); these already
exist in `dev`, and `run_local` sets them for local stacks.

### 3.1 `agent-harness-service`, config `prd` — **Needs approval**

From `services/agent_harness_service/src/config.rs`
(`FirecrackerFleetSettings`, `computer_fleet`):

| Key | Required | Secret | Dev's value or shape | Production |
| --- | --- | --- | --- | --- |
| `COMPUTERS_FLEET` | Yes, to attach a fleet | No | `firecracker` | `firecracker`. Absent attaches no fleet; `docker` is refused outside local; `incus` attaches none. |
| `COMPUTERS_CONTROL_PLANE_ID` | Yes | No | three lowercase letters | ASCII letters, digits, `-`, `_`; distinct from dev's. Never change it once computers exist: a control plane reconciles only instances carrying its id. |
| `COMPUTERS_IMAGE`, `COMPUTERS_AGENT_IMAGE` | Only for a rollback to a harness older than the desired-image change | No | `macro-box-agent/2026-12-03e` | Read by no current harness: new computers boot each family's desired image (section 4). Set them to the desired images while a deployed rollback image still reads them; delete them from `dev` and `prd` once none does. |
| `COMPUTERS_FIRECRACKER_CLIENT_CERT` | Yes | No (public) | PEM | `control-plane-prod.crt` from 1.2 |
| `COMPUTERS_FIRECRACKER_CLIENT_KEY` | Yes | Yes | PEM | `control-plane-prod.key` from 1.2 |
| `COMPUTERS_ROLLOUT_ALLOWLIST` | No | No | set in dev | **Never set in production**: the harness and the authentication service refuse to start with any non-blank value there (`RolloutAllowlist::parse`). |

A blank required value fails startup with the key's name. Dev also holds
`COMPUTERS_HOST_NAME` and `COMPUTERS_DOCKER_MEMORY_GB` (Docker fleets only),
`COMPUTERS_HOST_RESERVE_GB` and `COMPUTERS_OVERSELL_FACTOR` (read by nothing;
overcommit is per host row) and `COMPUTERS_INCUS_*` (retired): do not copy
them to production.

Set them without printing values (`doppler secrets set` prints what it set,
so send its output to `/dev/null`):

```sh
set_prd() {
  doppler secrets set "$@" --project agent-harness-service --config prd > /dev/null
}
set_prd COMPUTERS_FLEET firecracker
set_prd COMPUTERS_CONTROL_PLANE_ID <id>
set_prd COMPUTERS_FIRECRACKER_CLIENT_CERT < control-plane-prod.crt
set_prd COMPUTERS_FIRECRACKER_CLIENT_KEY < control-plane-prod.key
```

**Verify:** the `--only-names` listing shows all four; no allowlist key.

### 3.2 `authentication-service`, config `prd` — **Needs approval**

Set `COMPUTERS_AGENT_EFFECTS=true`. It runs the agents worker, the only
consumer of `UndoAgentInvite`: without it, a teammate whose computer was
released keeps its seat and nothing alerts. Any value other than `true` or
`false` fails startup.
**Verify:** the key is listed by name.

### 3.3 Redeploy both services — **Needs approval**

Redeploy the release already on production, so only configuration changes:

```sh
gh workflow run deploy-service-generic.yml --ref <release tag> \
  -f service=agent-harness-service -f environment=prod
gh workflow run deploy-service-generic.yml --ref <release tag> \
  -f service=authentication-service -f environment=prod
```

A green deploy does not mean the old tasks stopped
(`continueBeforeSteadyState`). Wait until each service has one deployment:
`aws ecs describe-services --cluster <cluster> --services <service>
--query 'services[0].deployments[].{status:status,running:runningCount}'`
lists one `PRIMARY` and nothing else.
**Verify:** no `no computer fleet attached` warning from the new tasks;
section 2's check passes; the authentication service no longer logs
`computers agents worker off`.

## 4. Stage the image and its goldens

A new computer restores from its host's golden of its image and shape. The
host builds a golden only from an image it holds, and only an image rollout
stages image files on a host. The harness's goldens pass (every 60 s,
`computer.goldens.ensure`) then keeps the goldens of each family's desired
image ready on every **admitting** host, but cannot stage files: a host lacking the image logs `a host lacks an image new computers are
created from; an image upgrade stages it`.

The harness's image upgrade pass runs in every environment, and an upgrade
may name no computers: it stages the image and builds its goldens on every
admitting host, so a new production fleet can get its first golden. The
**Firecracker image rollout** workflow takes `prod` (dispatched from `main`
by a repository admin or maintainer): it reads the `prd` operator key from
Doppler and rolls out through the images commands. The standalone
[`image-upgrade` CLI](../../crates/ai/teammates/hosted_runtimes/cli/AGENTS.md#image-upgrades)
requires `--environment dev` and verifies the dev RDS target.

1. Choose an image already proven on dev. Read its version and source commit
   from a successful dev run:

   ```sh
   gh run list --workflow firecracker-image-rollout.yml --limit 5
   gh run view <run id> --log | grep -m1 'rolling '
   ```

   Its source commit must contain #13270 and should be at or after the
   production release's commit (see **Known traps**). Dispatching the same
   version and commit reuses the published files without rebuilding.
2. **Needs approval.** Open the host to purchases so staging and the goldens
   pass include it. `enable-macro-computers` is still off, so no purchase can
   land:

   ```bash
   teammates_admin --env prod hosts edit firecracker-prod-1 --admitting true
   ```

3. **Needs approval.** Dispatch **Firecracker image rollout** from `main`
   with `environment=prod`, `image_version` and `source_sha` from step 1
   (only a repository admin or maintainer may). The run first checks
   `packages/teammate` at `source_sha` (`bun run check`) and refuses to build
   if it fails; it then publishes (or reuses) the files, runs `teammates_admin
   --env prod images publish`, waits until every admitting host has staged the image and
   built its goldens (`images wait-staged`), and makes it both families'
   desired image (`images set-desired agent`, then `regular`).
4. New computers boot it; existing ones converge onto it. No redeploy. To set
   a family's image by hand instead, `teammates_admin --env prod images
   set-desired <family> <version>`, once `teammates_admin --env prod images
   releases` shows it staged.

**Verify:** harness logs show `image and its goldens ready on every host` for
the upgrade; no `a golden of an image new computers are created from failed
to build` and no `a host lacks an image new computers are created from`
warning for `firecracker-prod-1` afterwards (the `computer.goldens.ensure`
span's `image_missing` count is 0);
over IAP, `firecracker-host client --endpoint <endpoint file> goldens` lists
the image's goldens as ready.

## 5. Turn it on for staff only — **Needs approval**

- `enable-agent-teammates` (PostHog) gates teammates as a whole and already
  covers staff.
- `enable-macro-computers` (PostHog) gates buying a computer, and inviting a
  teammate buys one (`require_purchase_rollout`, checked for the inviter).
  It is the only production gate: `COMPUTERS_ROLLOUT_ALLOWLIST` is refused in
  production (section 3.1).

Add a release condition to `enable-macro-computers` matching staff only, the
same audience as `enable-agent-teammates`; leave the rollout at 0 % for
everyone else. The staff team also needs a paid plan that is not trialing
(`ports::PaidPlan`); a trialing team is refused.
**Verify:** a staff account that is an admin or owner of its team sees
**Invite Agent** in the team's Members settings (members don't);
a non-staff account on another team does not see Settings → Computers.

## 6. Smoke test

Create one teammate as a staff member who is an admin or owner of the team.
Find its computer, the team's newest, and read its setup:

```sh
teammates_admin --env prod computers list --team <team id> --limit 1
teammates_admin --env prod computers show <computer id>
```

| Check | Expected |
| --- | --- |
| Setup milestones | reserved, provisioned, booting, connected, agent delivered, agent online, in that order; no `waited for host capacity` line |
| Online | agent online within about 10 s of reserved (dev's measure); the web app's `team-agent.add` span ends without a refusal |
| Image and host | the image is the staged version; the host is the new host |
| Hello | a DM from the teammate to its creator within about 10-20 s of agent online |

Traces, in Datadog APM (`env:prod`; production keeps default sampling, so
search within the 15-minute live window):

- `operation_name:computer.setup @computer_id:<id>` and its phase spans
  `computer.setup.create`, `.boot`, `.agent_handoff`, `.agent_start`
  ([setup traces](computer-setup-traces.md)).
- `service:macro-agent operation_name:agent.start` with its `agent.start.*`
  children (`agent.start.capabilities`, `agent.start.addresses`, ...) and
  `agent.online.report`; no `agent.start.failed`.
- `service:macro-agent operation_name:agent.scheduled_wake
  @agent.schedule.owner_dm:posted`: the hello was posted.

Then, each with a visible result:

1. **DM reply:** send the teammate a DM; it answers (`chat.turn` span with
   `posted`).
2. **Browse:** ask it to open a public page and report its title.
3. **Mail:** send mail to its address and ask it to reply (skip if section
   0.6 said the mailbox provider is not ready).
4. **Passwords:** ask it to save a test credential (skip without production
   OpenBao).
5. **Take over and hand back:** open its screen from the DM, take over, hand
   back ([agent screen guide](../agent-guide/agent-screen.md)).
6. **Remove:** remove the teammate from Members.
   **Verify:** its computer's phase becomes `destroying` and it leaves the
   team's computer list; no `agent invite undo abandoned` log.

If the agent never comes online: the harness redelivers it every 20 s and
gives up after `AGENT_START_DEADLINE` (3 minutes) with
`Failure::AgentNotStarted`. The first give-up leaves the computer for a
retry; the second (`MAX_FIRST_START_FAILURES`) releases it and takes the
teammate back. Retry once, after fixing the cause, as the operator — **Needs
approval**:

```sh
teammates_admin --env prod computers retry <computer id>
```

under `agent-harness-service`'s `prd` config, never printing its
`TEAMMATES_OPERATOR_KEY` ([operator guide](teammates-admin.md#running-it)). It prints its status; a conflict means it has
not given up.

### 6.1 Remove or recreate a teammate on its owner's behalf — **Needs approval**

Use `agents remove` and `agents create` with `--env prod` and the `prd`
config, a dry run first:
[operator guide](teammates-admin.md#remove-or-recreate-a-teammate-on-someones-behalf).

## 7. Monitoring

Defined in `infra/stacks/monitoring/monitors/`; the stack is applied by hand,
with approval, so check in Datadog that each production monitor exists before
relying on it.

| File | Monitors |
| --- | --- |
| `computers.ts` | `[PROD] Computers: {{computer_id.name}} needs an operator` (pages), `[PROD] Computers: agent not taken back for {{computer_id.name}}` |
| `firecracker.ts` | Restore p95 slow, create, hibernate and wake failures, host agent unhealthy, memory above high watermark, reconcile drift, golden publication failed, golden secret scan refused; the **Firecracker computer alerts** dashboard ([runbook](firecracker-computers.md)) |
| `computer-capacity.ts` | Sold units per host and fleet, warn 70 %, alert 85 % ([capacity](computer-capacity.md)) |
| `agent-browser-proxies.ts` | `[PROD] Agent browser proxies: pool exhausted` (pages), `pool running low`, `{{proxy_id.name}} marked bad` |
| `harness-presence.ts` | `[PROD] Harness presence: {{harness.name}} online but reported offline` |
| `teammate-skills.ts` | `Teammate skill version failing` and the **Teammate skills** dashboard |

`teammate-traces.ts` keeps every teammate span on dev only.

## 8. Rollback

Never delete a host's durable disk or its pool: it holds every computer.

1. **Needs approval.** Turn `enable-macro-computers` off for staff: no new
   computers or teammates.
2. Remove the test teammates through Members: this releases their computers
   and mailboxes.
3. To stop new purchases landing on the host while keeping its computers:
   **Needs approval** `teammates_admin --env prod hosts edit firecracker-prod-1
   --admitting false`.
4. For a bad image: **Needs approval** set each family's desired image back
   to the last good version (`teammates_admin --env prod images set-desired`); the
   harness's convergence pass moves existing computers back to it.
5. To detach the fleet entirely: **Needs approval** delete `COMPUTERS_FLEET`
   from `prd` and redeploy; the harness logs `no computer fleet attached`.
6. Never roll the harness back below the release with the daemon rename
   (#14153) once a computer row exists: older builds can't read any computer
   (Known traps).

## Known traps

- **Template and image skew.** A new teammate's `agent.json` comes from the
  harness's built-in `packages/starter-agent` template, but its runtime comes
  from the image. An image older than the harness can't parse a key the
  template added: before #13270 that runtime exited 78 in a loop with no span,
  and the start ended as a bare `agent_not_started` after 3 minutes. From
  #13270 on, unknown keys are reported (`teammate.settings.unknown_keys`) and
  ignored. Keep images current with the harness.
- **No golden from a skipped rollout.** Before #13273 a rollout whose
  computers were all skipped staged files but built no golden, and the first
  create waited for the build (73 s on dev). Production needs #13273 in both
  the harness and the rollout path, and a rollout that accepts no computers
  (section 4).
- **Goldens only on admitting hosts.** Staging and the goldens pass cover
  admitting hosts only; a host kept at `admitting = false` gets neither.
- **Daemon rename mid-roll.** The release with #14153 renames the timer
  `macrod_missing` to `daemon_missing`, the computer state keys
  `macrod_connected` and `macrod_misses` to `daemon_connected` and
  `daemon_misses`, and the `restart_macrod` effect to `restart_daemon`.
  Migrations run before the roll, so old harness tasks fail on computer rows
  until they stop (wait for one deployment, 3.3). A temporary trigger
  rewrites anything an old task writes under the old names, so no step is
  needed; the release after drops it. There is no down migration.
- **Old ECS tasks linger.** After a deploy reports success, old tasks run for
  minutes and still serve with the old configuration. Wait for one deployment
  (3.3) before testing.
- **First-start give-ups.** A computer that fails its first start once waits
  for a retry (6, retry route); a second failure releases it and takes the
  teammate back, so retry only after fixing the cause.
- **Shared egress addresses.** Dev and production harnesses leave through the
  same NAT; only the client certificate tells them apart (1.1).
- **Guest protocol bumps.** A harness closes a guest daemon whose hello names
  another `PROTOCOL_VERSION` (`teammate_guest_protocol`), and an image's
  daemon speaks only its own. A release that bumps it (e.g. #14165, 1 to 2;
  the screen, clipboard and home commands, 2 to 3) goes harness first, then an image rollout built from the same or a later
  commit, back to back: between the two every agent computer's socket is
  refused, so agents get no delivery, runtime update or restart (they keep
  running what they have) until their image upgrade lands. After three missed
  daemons (about 9 minutes) each computer pages `computer needs an operator`
  and has its daemon restarted, which cannot help: keep the gap short. Roll
  the image as an upgrade, not a recreate, so `/home` and the daemon's
  credential stay. An image upgrade needs no connected daemon (it replaces
  the refused one); it still waits for an idle computer, with no turn or open
  screen, before the idle deadline. From protocol 3 a new capability is no
  bump: a harness sets aside names it doesn't know (the connect span's
  `unknown_capabilities`) and sends them nothing, so only a removed or
  changed shape needs this order.
- **Host agents before a harness that enrolls agents without a pairing.**
  From the release that dropped agent computers' harness pairings, the
  harness creates an agent computer with no `pairingId`. A Firecracker host
  agent from before it refuses that create, so roll the host agents first;
  they also restart `teammate-guest.service`, not macrod's units, when an
  unclaimed agent computer is enrolled again.
- **Stored daemon state changes need a recreate.** The guest daemon keeps its
  credential, generation and deployment under `/home/.system/teammate-guest/`,
  which an image upgrade keeps, and there is no compatibility shim. An image
  whose daemon reads that state differently (a new required field, as #14162's
  `environment` in `deployment.json`) cannot start on a computer that stored it
  under an older image: its daemon never connects, the upgrade rolls the
  computer back, and with a protocol bump the rollback fails too. Recreate the
  computers enrolled before such a change instead of upgrading them; the image
  changes that need this are listed in the rollout runbook (section 4).
