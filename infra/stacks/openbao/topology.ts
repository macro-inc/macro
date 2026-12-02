// The account vault's shape, from stack config. Every environment runs the
// same code; only these values differ (`Pulumi.<stack>.yaml`).
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';

/** Raft needs a majority, so an even count adds a node without adding tolerance. */
const MAX_NODES = 5;

export type VaultTopology = {
  /** Raft voters, one EC2 instance and EBS volume each. */
  nodeCount: number;
  /** x86_64 only: the image and the seal plugin are linux/amd64. */
  instanceType: string;
  /** The name DSS calls and the ACM certificate covers. */
  hostname: string;
  /** A /16, carved into one /24 per zone. Distinct per environment. */
  vpcCidr: string;
  /**
   * A second region for disaster recovery: the seal key and the snapshot key
   * become multi-Region keys with a replica there, and snapshots replicate to
   * a bucket there. Unset, everything stays in the stack's region. Only
   * settable before the first deploy: a key can't become multi-Region later.
   */
  replicaRegion?: string;
  /** How long Object Lock keeps each Raft snapshot (governance mode). */
  snapshotRetentionDays: number;
  /** The main-account legacy vault (`legacy-vault.ts`) still runs beside this one. */
  legacyVault: boolean;
};

/**
 * x86_64 Nitro families: the image and the seal plugin are linux/amd64, and
 * the node finds its volume by its NVMe name.
 */
const INSTANCE_FAMILIES: ReadonlySet<string> = new Set([
  't3',
  't3a',
  'm5',
  'm5a',
  'm5n',
  'm6i',
  'm6a',
  'm7i',
  'm7i-flex',
  'm7a',
  'c5',
  'c6i',
  'c6a',
  'c7i',
  'c7a',
  'r5',
  'r6i',
  'r6a',
  'r7i',
  'r7a',
]);

export function parseInstanceType(instanceType: string): string {
  const family = /^([a-z0-9-]+)\.[a-z0-9]+$/.exec(instanceType)?.[1];
  if (!family || !INSTANCE_FAMILIES.has(family)) {
    throw new Error(
      `openbao:instanceType must be an x86_64 Nitro type (${[...INSTANCE_FAMILIES].join(', ')}), not ${instanceType}`
    );
  }
  return instanceType;
}

export function parseNodeCount(nodeCount: number): number {
  if (
    !Number.isInteger(nodeCount) ||
    nodeCount < 1 ||
    nodeCount > MAX_NODES ||
    nodeCount % 2 === 0
  ) {
    throw new Error(
      `openbao:nodeCount must be 1, 3 or 5 (an odd Raft quorum), not ${nodeCount}`
    );
  }
  return nodeCount;
}

/** The first two octets of a `a.b.0.0/16`, for `a.b.<zone>.0/24` subnets. */
export function parseVpcCidr(vpcCidr: string): string {
  const match = /^(10\.\d{1,3})\.0\.0\/16$/.exec(vpcCidr);
  if (!match) {
    throw new Error(
      `openbao:vpcCidr must be a 10.x.0.0/16 block, not ${vpcCidr}`
    );
  }
  return match[1];
}

/** A region other than the stack's own, such as `us-west-2`. */
export function parseReplicaRegion(
  replicaRegion: string | undefined,
  region: string
): string | undefined {
  if (replicaRegion === undefined) return undefined;
  if (!/^[a-z]{2}-[a-z]+-\d$/.test(replicaRegion) || replicaRegion === region) {
    throw new Error(
      `openbao:replicaRegion must be an AWS region other than ${region}, not ${replicaRegion}`
    );
  }
  return replicaRegion;
}

/** At least a day (Object Lock's minimum), at most a year. */
export function parseSnapshotRetentionDays(days: number): number {
  if (!Number.isInteger(days) || days < 1 || days > 365) {
    throw new Error(
      `openbao:snapshotRetentionDays must be a whole number of days from 1 to 365, not ${days}`
    );
  }
  return days;
}

/** Node `index` goes to zone `index mod zones`, so three nodes span three zones. */
export function zoneIndexForNode(index: number, zoneCount: number): number {
  return index % zoneCount;
}

/**
 * A node's fixed address in its zone's `/24`: `.10` plus its index, clear of
 * the four addresses AWS reserves at the start of every subnet.
 */
export function nodeAddress(
  cidrPrefix: string,
  zoneIndex: number,
  index: number
): string {
  return `${cidrPrefix}.${zoneIndex}.${10 + index}`;
}

export function readTopology(): VaultTopology {
  const config = new pulumi.Config();
  const vpcCidr = config.require('vpcCidr');
  parseVpcCidr(vpcCidr);
  return {
    nodeCount: parseNodeCount(config.requireNumber('nodeCount')),
    instanceType: parseInstanceType(config.require('instanceType')),
    hostname: config.require('hostname'),
    vpcCidr,
    replicaRegion: parseReplicaRegion(
      config.get('replicaRegion'),
      aws.config.requireRegion()
    ),
    snapshotRetentionDays: parseSnapshotRetentionDays(
      config.requireNumber('snapshotRetentionDays')
    ),
    legacyVault: config.getBoolean('legacyVault') ?? false,
  };
}
