# Macro computers hosts

NixOS hosts that run Macro computer VMs. `nix/hosts.nix` exports
`nixosConfigurations.<host>`; the NixOS modules live in `_nixos/` (the
underscore keeps `import-tree` from loading them as flake-parts modules).

| File | Contents |
| --- | --- |
| `_nixos/firecracker-host.nix` | Firecracker host: pinned v1.18.0 firecracker + jailer, storage (`zfs`: `tank/firecracker`, computers as clones of golden snapshots, OpenZFS 2.4.1+ and block-cloning checks, the ARC cap; or `xfs`), kernel hardening (no io_uring, kexec, user namespaces; ptrace 2; no lockdown LSM in nixpkgs' kernel), KSM off, host input nftables scoped to the uplink and tunnel (the agent adds its guest tables), optional WireGuard tunnel, the agent unit (delegated cgroup, `KillMode=process`, TLS as credentials), an mTLS health check, the Datadog agent (OTLP on 127.0.0.1:4317), and with `alloy.enable` Grafana Alloy: host and per-computer metrics, a copy of the agent's spans (OTLP on 127.0.0.1:14317) and its units' journal. `_nixos/firecracker-host-test.nix` is its NixOS test (`checks.firecracker-host`; the VM lifecycle needs nested KVM). Provisioning: `docs/guides/firecracker-host-provisioning.md`. |
| `_nixos/gcp.nix` | GCE boot modules, DHCP, MTU, metadata NTP, guest agent, OS Login, root sshd with `keys/admin.pub`, and serial console. |
| `_nixos/firecracker-prod-1.nix` | The production host (`nixosConfigurations.firecracker-prod-1`): disko layout (boot disk, pool `tank` on the durable disk), agent API on the NIC to the harness's NAT (S-17 exception, no tunnel yet). |
| `_nixos/certs/` | Public client certificates of the control planes a host trusts (`clientCertificates`); their keys live only in Doppler. |
| `_nixos/keys/admin.pub` | Root's authorized SSH key (over IAP). |


## Configuration formats

Use NixOS structured options for host config (sysctl, networking, systemd).
