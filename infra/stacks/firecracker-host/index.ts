// A GCP host for Firecracker computers. See AGENTS.md.
import * as gcp from '@pulumi/gcp';
import * as pulumi from '@pulumi/pulumi';

// Not `stack` from packages/shared: its module reads the AWS region at load
// and throws without one, and this is the one GCP stack.
const stack = pulumi.getStack();
const config = new pulumi.Config();
const gcpConfig = new pulumi.Config('gcp');
const project = gcpConfig.require('project');
const zone = gcpConfig.require('zone');
const region = zone.split('-').slice(0, 2).join('-');

/** Where KVM comes from: nested virtualization on a VM shape, or bare metal. */
const HOST_KINDS = ['nested', 'metal'] as const;
type HostKind = (typeof HOST_KINDS)[number];

function isHostKind(value: string): value is HostKind {
  return HOST_KINDS.some((kind) => kind === value);
}

/** The one durable disk: the ZFS pool every computer lives on. */
interface DurableDisk {
  /** `pd-ssd` on N2; `hyperdisk-balanced` on C3, N4 and Z3 (and metal). */
  type: 'pd-ssd' | 'hyperdisk-balanced';
  sizeGb: number;
  /** Hyperdisk Balanced only: IOPS and MiB/s, provisioned apart from size. */
  provisionedIops?: number;
  provisionedThroughput?: number;
  /**
   * `google` (the default): Google-owned keys. `cmek`: the stack's Cloud KMS
   * key (needs `cmek`). GCP cannot re-key a disk, so `cmek` is a new disk,
   * `<hostName>-durable-cmek`, made from `sourceSnapshot`; see
   * docs/design/firecracker-host-cmek.md.
   */
  encryption?: Encryption;
  /**
   * `encryption: cmek` only: the snapshot of the Google-key disk the new disk
   * starts from. Read at creation only; leave it set or remove it after.
   */
  sourceSnapshot?: string;
  /**
   * `encryption: cmek` only: keep the old Google-key disk, detached and
   * protected, for rollback (default true). Set false only after it has been
   * unprotected on purpose (`pulumi state unprotect`).
   */
  keepGoogleKeyDisk?: boolean;
  /**
   * `encryption: cmek` only: keep the Google-key disk attached (as `durable`)
   * next to the CMEK one (as `durable-cmek`) while the pool mirrors onto it.
   */
  attachGoogleKeyDisk?: boolean;
}

/** Who holds a disk's key. */
const ENCRYPTIONS = ['google', 'cmek'] as const;
type Encryption = (typeof ENCRYPTIONS)[number];

function isEncryption(value: string): value is Encryption {
  return ENCRYPTIONS.some((encryption) => encryption === value);
}

/** The stack's Cloud KMS key, for disks with `encryption: cmek`. */
interface Cmek {
  /** Days between automatic key rotations (new disks use the new version). */
  rotationPeriodDays?: number;
}

const hostName = config.require('hostName');
const hostKindValue = config.require('hostKind');
if (!isHostKind(hostKindValue)) {
  throw new Error(`hostKind must be one of ${HOST_KINDS.join(', ')}`);
}
const hostKind: HostKind = hostKindValue;
const machineType = config.require('machineType');
if ((hostKind === 'metal') !== machineType.endsWith('-metal')) {
  throw new Error(
    `hostKind ${hostKind} does not match machineType ${machineType}`
  );
}
const durableDisk = config.requireObject<DurableDisk>('durableDisk');
if (hostKind === 'metal' && durableDisk.type !== 'hyperdisk-balanced') {
  throw new Error(
    'metal shapes attach Hyperdisk only: durableDisk.type must be hyperdisk-balanced'
  );
}
const cmek = config.getObject<Cmek>('cmek');
const durableEncryption = durableDisk.encryption ?? 'google';
const bootDiskEncryption = config.get('bootDiskEncryption') ?? 'google';
for (const [name, value] of [
  ['durableDisk.encryption', durableEncryption],
  ['bootDiskEncryption', bootDiskEncryption],
] as const) {
  if (!isEncryption(value)) {
    throw new Error(`${name} must be one of ${ENCRYPTIONS.join(', ')}`);
  }
  if (value === 'cmek' && cmek === undefined) {
    throw new Error(`${name} is cmek: set cmek to create the key`);
  }
}
if (
  durableEncryption === 'google' &&
  (durableDisk.sourceSnapshot !== undefined ||
    durableDisk.keepGoogleKeyDisk !== undefined ||
    durableDisk.attachGoogleKeyDisk !== undefined)
) {
  throw new Error(
    'durableDisk.sourceSnapshot, keepGoogleKeyDisk and attachGoogleKeyDisk are for encryption: cmek only'
  );
}
const keepGoogleKeyDisk = durableDisk.keepGoogleKeyDisk ?? true;
const attachGoogleKeyDisk = durableDisk.attachGoogleKeyDisk ?? false;
if (attachGoogleKeyDisk && !keepGoogleKeyDisk) {
  throw new Error('durableDisk.attachGoogleKeyDisk needs keepGoogleKeyDisk');
}
const subnetCidr = config.require('subnetCidr');
// The agent API (TCP `agentPort`) on the NIC, for a control plane without a
// tunnel (dev only). Production hosts leave it empty and use the tunnel.
const controlPlaneSources =
  config.getObject<string[]>('controlPlaneSources') ?? [];
// Same default as the NixOS module's `macro.firecrackerHost.port`.
const agentPort = config.getNumber('agentPort') ?? 8444;
// The WireGuard gateway's public addresses: the only sources of UDP 51820.
const tunnelGatewaySources =
  config.getObject<string[]>('tunnelGatewaySources') ?? [];
// Same default as the module's `macro.firecrackerHost.tunnel.listenPort`.
const tunnelPort = config.getNumber('tunnelPort') ?? 51820;
// The installer image; nixos-anywhere replaces it with NixOS on first install.
const installerImage =
  config.get('installerImage') ?? 'ubuntu-os-cloud/ubuntu-2404-lts-amd64';

// IAP's TCP forwarding range: the only SSH source.
const IAP_SOURCE_RANGE = '35.235.240.0/20';
const NETWORK_TAG = 'firecracker-host';
// The label keys every Macro stack tags with.
const labels = {
  project: 'firecracker-host',
  environment: stack,
  tech_lead: 'wolf',
};

// GCP service account ids are 6-30 characters.
const SERVICE_ACCOUNT_ID_MAX_LENGTH = 30;
const serviceAccountId = `firecracker-${hostName}`;
if (serviceAccountId.length > SERVICE_ACCOUNT_ID_MAX_LENGTH) {
  throw new Error(
    `service account id ${serviceAccountId} is longer than ${SERVICE_ACCOUNT_ID_MAX_LENGTH} characters: shorten hostName`
  );
}

// --- Identity: logs and metrics only (S-11) ---------------------------------

const serviceAccount = new gcp.serviceaccount.Account(
  `${hostName}-service-account`,
  {
    accountId: serviceAccountId,
    displayName: `Firecracker host ${hostName}: logs and metrics only`,
  }
);
const ROLES = ['roles/logging.logWriter', 'roles/monitoring.metricWriter'];
for (const role of ROLES) {
  new gcp.projects.IAMMember(`${hostName}-${role.split('/')[1]}`, {
    project,
    role,
    member: pulumi.interpolate`serviceAccount:${serviceAccount.email}`,
  });
}

// --- Encryption key (CMEK) ----------------------------------------------------

// One key per host, in the disks' region. Key rings and keys cannot be
// deleted, only their versions destroyed, so both are protected. Disabling or
// destroying the key's versions makes the host's disks unreadable: that is
// the crypto-shred lever, and an outage if pulled by mistake.
const DAY_SECONDS = 24 * 60 * 60;
const DEFAULT_ROTATION_DAYS = 90;
// Destroying a version waits this long first, so a mistaken destroy can be
// cancelled (GCP's maximum is 120 days).
const DESTROY_SCHEDULED_DAYS = 30;
const kms = cmek === undefined ? undefined : createKmsKey(cmek);
const kmsKey = kms?.key;
// Disks under the key wait for Compute Engine's grant on it.
const kmsGrants = kms === undefined ? [] : [kms.grant];

function createKmsKey(settings: Cmek): {
  key: gcp.kms.CryptoKey;
  grant: gcp.kms.CryptoKeyIAMMember;
} {
  const kmsApi = new gcp.projects.Service(`${hostName}-cloudkms`, {
    project,
    service: 'cloudkms.googleapis.com',
    // Other users of KMS in the project must not lose it with this stack.
    disableOnDestroy: false,
  });
  const keyRing = new gcp.kms.KeyRing(
    `${hostName}-key-ring`,
    { name: hostName, location: region, project },
    { protect: true, dependsOn: [kmsApi] }
  );
  const rotationDays = settings.rotationPeriodDays ?? DEFAULT_ROTATION_DAYS;
  const key = new gcp.kms.CryptoKey(
    `${hostName}-disks-key`,
    {
      name: 'disks',
      keyRing: keyRing.id,
      purpose: 'ENCRYPT_DECRYPT',
      rotationPeriod: `${rotationDays * DAY_SECONDS}s`,
      destroyScheduledDuration: `${DESTROY_SCHEDULED_DAYS * DAY_SECONDS}s`,
      versionTemplate: {
        algorithm: 'GOOGLE_SYMMETRIC_ENCRYPTION',
        protectionLevel: 'SOFTWARE',
      },
      labels,
    },
    { protect: true }
  );
  // Compute Engine's service agent wraps and unwraps the disks' keys; the
  // host's own service account gets nothing (S-11).
  const projectNumber = gcp.organizations
    .getProjectOutput({ projectId: project })
    .apply((found) => found.number);
  const grant = new gcp.kms.CryptoKeyIAMMember(
    `${hostName}-disks-key-compute`,
    {
      cryptoKeyId: key.id,
      role: 'roles/cloudkms.cryptoKeyEncrypterDecrypter',
      member: pulumi.interpolate`serviceAccount:service-${projectNumber}@compute-system.iam.gserviceaccount.com`,
    }
  );
  return { key, grant };
}

// --- Network ------------------------------------------------------------------

const network = new gcp.compute.Network(`${hostName}-network`, {
  name: `${hostName}-network`,
  autoCreateSubnetworks: false,
  description: 'Firecracker computer hosts',
});
const subnet = new gcp.compute.Subnetwork(`${hostName}-${region}`, {
  name: `${hostName}-${region}`,
  network: network.id,
  region,
  ipCidrRange: subnetCidr,
  privateIpGoogleAccess: true,
});

// Ingress is denied unless a rule below admits it; egress stays open
// (guests reach the internet through the host's masquerade).
new gcp.compute.Firewall(`${hostName}-iap-ssh`, {
  network: network.id,
  direction: 'INGRESS',
  sourceRanges: [IAP_SOURCE_RANGE],
  targetTags: [NETWORK_TAG],
  allows: [{ protocol: 'tcp', ports: ['22'] }],
});
if (controlPlaneSources.length > 0) {
  new gcp.compute.Firewall(`${hostName}-agent-api`, {
    network: network.id,
    direction: 'INGRESS',
    sourceRanges: controlPlaneSources,
    targetTags: [NETWORK_TAG],
    allows: [{ protocol: 'tcp', ports: [String(agentPort)] }],
  });
}
if (tunnelGatewaySources.length > 0) {
  new gcp.compute.Firewall(`${hostName}-wireguard`, {
    network: network.id,
    direction: 'INGRESS',
    sourceRanges: tunnelGatewaySources,
    targetTags: [NETWORK_TAG],
    allows: [{ protocol: 'udp', ports: [String(tunnelPort)] }],
  });
}

// Static, so the gateway's peer endpoint and the control plane's allowlist
// survive a stop.
const address = new gcp.compute.Address(`${hostName}-address`, {
  name: `${hostName}-address`,
  region,
  addressType: 'EXTERNAL',
  networkTier: 'PREMIUM',
});

// --- Durable disk -------------------------------------------------------------

// Every computer's disks, goldens and hibernation files: never deleted with
// the stack.
function durableDiskArgs(): gcp.compute.DiskArgs {
  return {
    zone,
    type: durableDisk.type,
    size: durableDisk.sizeGb,
    provisionedIops:
      durableDisk.type === 'hyperdisk-balanced'
        ? durableDisk.provisionedIops
        : undefined,
    provisionedThroughput:
      durableDisk.type === 'hyperdisk-balanced'
        ? durableDisk.provisionedThroughput
        : undefined,
    labels,
  };
}

// The Google-key disk: the only one until a host moves to CMEK, then kept
// (detached unless `attachGoogleKeyDisk`) for rollback.
const googleKeyDisk =
  durableEncryption === 'google' || keepGoogleKeyDisk
    ? new gcp.compute.Disk(
        `${hostName}-durable`,
        { ...durableDiskArgs(), name: `${hostName}-durable` },
        { protect: true }
      )
    : undefined;

const cmekDisk =
  durableEncryption === 'cmek'
    ? new gcp.compute.Disk(
        `${hostName}-durable-cmek`,
        {
          ...durableDiskArgs(),
          name: `${hostName}-durable-cmek`,
          snapshot: durableDisk.sourceSnapshot,
          diskEncryptionKey: { kmsKeySelfLink: kmsKey?.id },
        },
        {
          protect: true,
          // The snapshot only seeds the disk; dropping it from config later
          // must not replace the disk.
          ignoreChanges: ['snapshot'],
          dependsOn: kmsGrants,
        }
      )
    : undefined;

// The disk the pool lives on, and what the instance attaches. Device names
// give /dev/disk/by-id/google-<deviceName> on the host (its disko layout).
const disk = cmekDisk ?? googleKeyDisk;
if (disk === undefined) {
  throw new Error('no durable disk');
}
const attachedDisks = [
  ...(googleKeyDisk !== undefined &&
  (cmekDisk === undefined || attachGoogleKeyDisk)
    ? [{ source: googleKeyDisk.id, deviceName: 'durable' }]
    : []),
  ...(cmekDisk !== undefined
    ? [{ source: cmekDisk.id, deviceName: 'durable-cmek' }]
    : []),
];

// --- Instance -----------------------------------------------------------------

const instance = new gcp.compute.Instance(
  hostName,
  {
    name: hostName,
    zone,
    machineType,
    deletionProtection: true,
    allowStoppingForUpdate: false,
    advancedMachineFeatures:
      hostKind === 'nested' ? { enableNestedVirtualization: true } : undefined,
    // Bare metal cannot live-migrate; nested VMs can.
    scheduling: {
      onHostMaintenance: hostKind === 'metal' ? 'TERMINATE' : 'MIGRATE',
      automaticRestart: true,
    },
    bootDisk: {
      autoDelete: true,
      // Metal shapes (C3, C4) attach Hyperdisk only.
      initializeParams: {
        image: installerImage,
        size: 100,
        type: hostKind === 'metal' ? 'hyperdisk-balanced' : 'pd-ssd',
      },
      // GCP cannot re-key a boot disk: changing this replaces the instance,
      // which deletion protection refuses. Set it when creating a host.
      kmsKeySelfLink: bootDiskEncryption === 'cmek' ? kmsKey?.id : undefined,
    },
    attachedDisks,
    networkInterfaces: [
      {
        subnetwork: subnet.id,
        // Metal shapes have only IDPF NICs; VM shapes use gVNIC.
        nicType: hostKind === 'metal' ? 'IDPF' : 'GVNIC',
        accessConfigs: [{ natIp: address.address, networkTier: 'PREMIUM' }],
      },
    ],
    serviceAccount: {
      email: serviceAccount.email,
      scopes: [
        'https://www.googleapis.com/auth/logging.write',
        'https://www.googleapis.com/auth/monitoring.write',
      ],
    },
    metadata: {
      'enable-oslogin': 'TRUE',
      'block-project-ssh-keys': 'TRUE',
    },
    tags: [NETWORK_TAG],
    labels,
  },
  // nixos-anywhere replaces the installer image in place.
  {
    ignoreChanges: ['bootDisk.initializeParams.image'],
    dependsOn: kmsGrants,
  }
);

export const instanceName = instance.name;
export const externalAddress = address.address;
export const internalAddress = instance.networkInterfaces.apply(
  (interfaces) => interfaces[0]?.networkIp
);
export const serviceAccountEmail = serviceAccount.email;
export const durableDiskName = disk.name;
export const durableDiskEncryption = durableEncryption;
export const disksKmsKey = kmsKey?.id;
