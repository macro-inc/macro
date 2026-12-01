# CMEK for Firecracker host disks

Status: plan. The Pulumi change lands switched off. Nothing has been applied.

## Why

Each Firecracker host stores everything a customer's computer holds on a
single durable disk, the ZFS pool `tank`. That includes guest disks, goldens,
and the hibernation files `mem` and `vmstate`, which hold the guest's memory
and therefore its secrets. The host's boot disk holds the host's own secrets
in `/var/lib/macro`: the WireGuard key, the agent's TLS keys, and the Datadog
key.

Today both disks use GCP's default encryption, with Google-owned keys. The
key does not show up anywhere we control, and our own GCP IAM is the only
thing that limits who can snapshot a disk or attach it elsewhere.

With CMEK, the disks are encrypted under a Cloud KMS key in our project. That
gives us three things:

- **Separate access control.** Reading a disk needs access to the key, not
  just to Compute Engine.
- **An audit trail.** Every use of the key is logged in Cloud Audit Logs.
- **An off switch.** Disabling the key makes every disk under it unreadable.
  That is the crypto-shred lever, for example when a host is retired.

| env | disk | today | after |
|---|---|---|---|
| dev | `firecracker-dev-1-durable` (hyperdisk-balanced, 2 TB) | Google-owned key | `firecracker-dev-1-durable-cmek` under `projects/macro-435922/locations/us-east4/keyRings/firecracker-dev-1/cryptoKeys/disks` |
| dev | boot disk (100 GB) | Google-owned key | CMEK the next time the host is replaced (see Boot disk) |
| prod | `firecracker-prod-1-durable` (4 TB) and boot disk | Google-owned key | CMEK from creation if the host does not exist yet, otherwise the same steps as dev |

## The Pulumi change (`infra/stacks/firecracker-host`)

All of it is opt-in through stack config. A stack that sets none of the new
keys previews with no changes.

- `cmek: { rotationPeriodDays?: 90 }` creates:
  - the key ring `<hostName>` in the disks' region;
  - the key `disks`: software protection level, rotated every 90 days, with a
    30-day wait before a version is destroyed;
  - `roles/cloudkms.cryptoKeyEncrypterDecrypter` on that key for the Compute
    Engine service agent (`service-<project number>@compute-system.iam.gserviceaccount.com`),
    and for no one else (finding S-11);
  - an enablement of `cloudkms.googleapis.com` that is never disabled on
    destroy.

  The key ring and the key are `protect`ed. GCP cannot delete either one.
- `durableDisk.encryption: cmek` adds a new disk, `<hostName>-durable-cmek`,
  encrypted with the key. It can be created empty (option B below) or from
  `durableDisk.sourceSnapshot` (option A); the snapshot field is ignored after
  creation. The disk is attached as device `durable-cmek`, so it shows up as
  `/dev/disk/by-id/google-durable-cmek`.
- `durableDisk.attachGoogleKeyDisk: true` keeps the old disk attached as
  `durable` alongside the new one while the pool moves.
- `durableDisk.keepGoogleKeyDisk` defaults to true. It keeps the old disk as a
  protected resource, detached once `attachGoogleKeyDisk` is false. Only set
  it to false after running `pulumi state unprotect` on that disk on purpose.
- `bootDiskEncryption: cmek` sets `bootDisk.kmsKeySelfLink`. GCP cannot change
  a boot disk's key, so on an existing host this means replacing the
  instance. Deletion protection refuses that, which is intended. Set it when
  creating a host.
- New stack outputs: `durableDiskName`, `durableDiskEncryption`, `disksKmsKey`.

The deployer needs `roles/cloudkms.admin` on the project, or at least on the
key ring, plus the permission to enable services. Deploys stay manual and
need explicit approval, as the stack's AGENTS.md says.

## Moving the pool

GCP cannot re-key a disk in place. Both supported ways of getting the data
onto a CMEK disk end with a new disk.

### Option B, recommended: ZFS mirror, no downtime

1. `pulumi up` with only `cmek` set. This creates the key and the grant and
   changes no disks.
2. `pulumi up` with `durableDisk.encryption: cmek` and
   `attachGoogleKeyDisk: true`. This creates an empty CMEK disk of the same
   size and attaches it next to the old one. The instance keeps running:
   attaching a disk is an in-place update, but check that the preview shows
   `update`, not `replace`.
3. On the host, run `zpool attach tank <google-durable vdev> /dev/disk/by-id/google-durable-cmek`.
   ZFS resilvers only the allocated blocks into the new side of the mirror,
   while computers keep running. Watch progress with `zpool status tank`. For
   time, plan on about the pool's used space divided by roughly 500–800 MB/s,
   the provisioned throughput, shared with live I/O. For a 1 TB pool that is
   about 30–40 min.
4. When the resilver is done and scrubbed clean, run
   `zpool detach tank <google-durable vdev>`. From here on the pool is only on
   the CMEK disk.
5. `pulumi up` with `attachGoogleKeyDisk: false`. This detaches the old disk
   and keeps it as a protected resource.
6. Check the result:
   - `gcloud compute disks describe <hostName>-durable-cmek` shows
     `diskEncryptionKey.kmsKeySelfLink`;
   - the host's `zpool status` lists only `google-durable-cmek`;
   - a hibernate and wake cycle works;
   - Cloud Audit Logs show Compute Engine using the key.
7. After the retention window (7 days for dev, 14 for prod), unprotect and
   delete the old disk. Its blocks are plaintext under Google's key until
   then.

Host follow-ups: the host file's `disko` layout and the provisioning guide
should name `google-durable-cmek`, so a host rebuild imports the right disk.
Importing finds the pool by its label either way.

**Rollback:**
- Before step 4: `zpool detach tank google-durable-cmek`, then drop
  `encryption: cmek`. Nothing is lost.
- After step 4: the old disk is stale from the moment of the detach, so do
  not attach it as-is. Mirror back onto it (steps 3–4 in reverse). If KMS
  itself is the problem, the old disk is still a copy of the pool as of step
  4.

### Option A: snapshot then new disk (GCP's documented path)

1. Stop admitting computers on the host, hibernate everything, stop the agent,
   and run `zpool export tank`.
2. Run `gcloud compute snapshots create ... --source-disk=<hostName>-durable --storage-location=us-east4 --kms-key=<key>`.
   Use the CMEK key for the snapshot as well, so no Google-key copy is left
   behind.
3. `pulumi up` with `encryption: cmek` and `sourceSnapshot` set, then run
   `zpool import tank` and start the agent.

Downtime runs from the export to the import: the snapshot time, roughly the
used data at a few hundred MB/s, plus creating the disk. After that the disk
fills in lazily from the snapshot, so reads are slow for a while. Use this
option only if mirroring is not possible, for example because the instance
shape cannot attach another disk.

## Boot disk

The boot disk holds host secrets but no customer data. Move it to CMEK the
next time the host is rebuilt, using the provisioning guide's "replacing a
lost host" path:

1. Create a new instance with `bootDiskEncryption: cmek`. Lifting deletion
   protection on the old instance is a deliberate, separate step.
2. Install without formatting the durable disk, and import `tank`.

Hibernated computers wake from their files and running ones cold-boot, so
this needs a maintenance window. Doing it during the durable-disk migration
only makes sense if the host has to be rebuilt anyway.

## Prod

If `firecracker-prod-1` has not been created yet, set the following in
`Pulumi.prod.yaml` before the first `pulumi up`, so that no migration is ever
needed:

```yaml
  firecracker-host:cmek: {}
  firecracker-host:bootDiskEncryption: cmek
  firecracker-host:durableDisk:
    # ...existing fields...
    encryption: cmek
    keepGoogleKeyDisk: false
```

In that case the stack never creates the Google-key disk at all, so
`keepGoogleKeyDisk: false` needs no unprotect. If the host already exists,
follow option B as for dev, after dev has run for a week.

## Cost

- KMS: about $0.06 per key version per month for a software key, and versions
  accumulate with rotation (about 4 a year). Disk key operations happen only
  at attach and create time, so they cost nothing to speak of. An HSM key
  would be about $1–2.50 per version per month; it isn't needed here.
- Overlap: a second disk of the same size for the migration plus the
  retention window. Hyperdisk Balanced capacity costs roughly $0.08 per GiB
  per month, plus provisioned IOPS and throughput above the baseline; check
  current us-east4 prices. That works out to about $160 a month pro rata for
  dev's 2 TB and $320 for prod's 4 TB, so about a week of overlap costs
  $40–80.
- Option A adds a snapshot that is deleted after the import.

## Risks and operations

- **Disabling or destroying the key's versions takes the host's disks
  offline.** Restrict `cloudkms.admin` and `cryptoKeyVersions.destroy`, and
  alert on `DisableCryptoKeyVersion` and `DestroyCryptoKeyVersion` in the
  audit logs. Destruction waits 30 days and can be cancelled during that
  time.
- **Rotation does not re-encrypt existing disks.** Each disk keeps the version
  it was created with. Never destroy an older version while a disk still uses
  it; the disk's `kmsKeySelfLink` shows which version that is.
- **KMS is needed when a disk is attached or a host boots, not while it
  runs.** A KMS outage in the region delays replacement or reboot, not
  running hosts.
- **Optional later:** the org policy `constraints/gcp.restrictNonCmekServices`
  for Compute Engine in the project, once every disk has been moved.

## Not in this change: ZFS native encryption

CMEK protects against reading the disk from outside the host. It does not
help against root on a running host, and it cannot remove a single computer's
data by destroying a key. Per-computer ZFS encryption keys would. However,
computers are `zfs clone`s of golden snapshots, and a clone shares its
origin's master key. Per-computer keys would therefore mean giving up clones,
or encrypting the goldens and accepting a key per golden. That is worth its
own spec. Today, deleting a computer destroys its dataset, which this change
does not alter.
