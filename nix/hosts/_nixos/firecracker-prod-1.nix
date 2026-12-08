# The production Firecracker host (infra/stacks/firecracker-host, stack
# prod). Provisioning: docs/guides/firecracker-host-provisioning.md and
# docs/runbooks/agent-teammates-prod.md, section 1. nix/hosts.nix adds disko
# and macro.firecrackerHost.package.
{
  imports = [
    ./gcp.nix
    ./firecracker-host.nix
  ];

  networking.hostName = "firecracker-prod-1";
  networking.hostId = "be70f27d";
  nixpkgs.hostPlatform = "x86_64-linux";
  system.stateVersion = "26.05";

  # GRUB on both firmware paths: a BIOS boot partition and an ESP.
  boot.loader.grub = {
    efiSupport = true;
    efiInstallAsRemovable = true;
  };

  disko.devices = {
    disk = {
      # Disks by their NVMe EUI: on a metal shape Hyperdisk is NVMe, the
      # installer has only `nvme-eui.*` links (GCE's `google-<disk name>`
      # ones come from udev rules it lacks), and the EUI stays with the disk
      # across resizes. A replaced disk gets a new EUI: read it with
      # `ls -l /dev/disk/by-id` and change it here.
      boot = {
        type = "disk";
        device = "/dev/disk/by-id/nvme-eui.53f64108b5bab88a0000000000000000";
        content = {
          type = "gpt";
          partitions = {
            bios = {
              size = "1M";
              type = "EF02";
            };
            ESP = {
              size = "512M";
              type = "EF00";
              content = {
                type = "filesystem";
                format = "vfat";
                mountpoint = "/boot";
                mountOptions = [ "umask=0077" ];
              };
            };
            root = {
              size = "100%";
              content = {
                type = "filesystem";
                format = "ext4";
                mountpoint = "/";
              };
            };
          };
        };
      };
      # The durable disk (`firecracker-prod-1-durable`). The pool takes the
      # whole disk: ZFS writes its own partition table and,
      # with autoexpand, grows into the disk when it is resized (runbook:
      # docs/runbooks/firecracker-computers.md, "Grow a host's storage pool").
      durable = {
        type = "disk";
        device = "/dev/disk/by-id/nvme-eui.1118d255b5bab8b70000000000000000";
        content = {
          type = "zfs";
          pool = "tank";
        };
      };
    };
    # The pool only: it mounts at /tank, and the module creates
    # tank/firecracker under it at boot.
    zpool.tank = {
      type = "zpool";
      options = {
        ashift = "12";
        autoexpand = "on";
      };
      rootFsOptions = {
        compression = "lz4";
        atime = "off";
        xattr = "sa";
      };
    };
  };

  macro.firecrackerHost = {
    # The stack's `internalAddress`: the agent API on the NIC (finding S-17,
    # no tunnel until the production WireGuard gateway exists).
    listenAddress = "10.203.0.2";
    # The harness's egress, its VPC's NAT (shared with dev).
    apiSources = [ "35.171.97.195" ];
    clientCertificates = [ ./certs/control-plane-prod.crt ];
    # ROOT_DISK_GIB in crates/ai/teammates/hosted_runtimes/core/src/image.rs.
    storage.goldenRootDiskGib = 32;
    datadog.apiKeyFile = "/var/lib/macro/datadog-api-key";
    environment = "prod";
  };
}
