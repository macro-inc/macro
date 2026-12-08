# firecracker-host stack

One GCP host for Firecracker computers: instance, its durable ZFS pool disk,
static address, IAP-SSH-only VPC and a logs-and-metrics-only service account.
The only GCP stack; hosts reach the AWS control plane over WireGuard. NixOS
goes on afterwards with nixos-anywhere
([provisioning guide](../../../docs/guides/firecracker-host-provisioning.md));
host software is `nix/hosts/_nixos/firecracker-host.nix`. Whether a host takes
computers (`admitting`) is set in the control plane, not here.

## Checks

From `infra/`: `bun run check`, `bunx biome check stacks/firecracker-host`.
Preview without touching Pulumi Cloud or GCP state, from this directory:

```sh
export PULUMI_BACKEND_URL=file://$TMPDIR/firecracker-host-state
export PULUMI_CONFIG_PASSPHRASE=preview-only
export GOOGLE_OAUTH_ACCESS_TOKEN=$(gcloud auth print-access-token)
pulumi stack select dev --create && pulumi preview --stack dev --diff
git checkout Pulumi.dev.yaml   # stack select writes an encryption salt into it
```

## Gotchas

- Deploys are manual and need explicit approval; the stack is deliberately not
  in `services-config.json`. One stack per host: copy `Pulumi.dev.yaml` with
  another `hostName`; every resource is named after it.
- `hostKind` must match `machineType`: `metal` only with a `-metal` shape
  (Hyperdisk only, IDPF NIC, `TERMINATE` on maintenance; `gcp.nix` loads `nvme`
  and `idpf` in the initrd), `nested` with any other shape.
- The durable disk is `protect`ed and the instance has deletion protection;
  removing either fails until protection is lifted on purpose. The disk
  outlives the instance; a replacement host imports its pool.
- `controlPlaneSources` serves the agent API on the NIC to the harness NAT
  (S-17 dev exception; prod temporarily uses it too with mTLS pinning the prod
  cert until the WireGuard gateway exists, then empties it for
  `tunnelGatewaySources` + `tunnel`).
- `internalAddress` reserves the NIC's internal IP (`listenAddress`); set only
  at creation (adding to an existing instance replaces it, blocked by deletion
  protection).
- The installer image is ignored after creation: nixos-anywhere replaces it.
- `agentPort` and `tunnelPort` default to the module's `port` and
  `tunnel.listenPort`; change both together.
- The stack reads `pulumi.getStack()`, not `stack` from `infra/packages/shared`:
  that module needs an AWS region at load.
