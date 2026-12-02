// Where the account vault's hourly Raft snapshots go: an Object-Locked,
// versioned S3 bucket encrypted with its own KMS key, and, with
// `openbao:replicaRegion`, a copy of both in that region. The nodes write the
// snapshots (`node-bootstrap.ts`); nothing here reads them.
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { DURABLE } from './constants';

/**
 * Governance, not compliance: no node, deploy role or operator can delete or
 * shorten a locked snapshot, but the break-glass permission set can (the bucket
 * policy denies the bypass to everyone else). Compliance would make a snapshot
 * undeletable by anyone, root included, for the whole retention, so a purge
 * that must reach backups, or a snapshot written by mistake, would have to
 * wait it out.
 */
export const SNAPSHOT_LOCK_MODE = 'GOVERNANCE';
/** Every snapshot's key starts with this; the nodes may write only here. */
export const SNAPSHOT_PREFIX = 'raft/';

/** Bucket names are global, so they carry the account and the region. */
export function snapshotBucketName(args: {
  clusterName: string;
  accountId: string;
  region: string;
}): string {
  return `${args.clusterName}-raft-snapshots-${args.accountId}-${args.region}`;
}

type Statement = aws.types.input.iam.GetPolicyDocumentStatementArgs;

export function createSnapshotStorage(args: {
  name: string;
  clusterName: string;
  accountId: string;
  region: string;
  replicaRegion: string | undefined;
  retentionDays: number;
  /** Who administers the snapshot key (the deploy role and break-glass). */
  keyAdministration: Statement;
  /** The break-glass permission set: the only principal that may bypass the lock or read for a restore. */
  breakGlassRolePattern: string;
  /** IAM path and boundary every role here takes (`vault.ts`). */
  rolePath: string;
  permissionsBoundary: string;
  stack: string;
  /** The node roles, which write snapshots. */
  writerRoleArns: pulumi.Input<string>[];
  tags: Record<string, string>;
  provider: aws.Provider;
  parent: pulumi.Resource;
}) {
  const {
    name,
    clusterName,
    accountId,
    region,
    replicaRegion,
    retentionDays,
    tags,
    provider,
    parent,
  } = args;
  const inAccount = { provider, parent };
  const regions =
    replicaRegion === undefined ? [region] : [region, replicaRegion];
  const viaS3 = {
    test: 'StringEquals',
    variable: 'kms:ViaService',
    values: regions.map((each) => `s3.${each}.amazonaws.com`),
  };

  // Replication's own role: it reads the source versions and writes the
  // replica, and nothing else.
  const replicationRole =
    replicaRegion === undefined
      ? undefined
      : new aws.iam.Role(
          `${name}-snapshot-replication-role`,
          {
            name: `${clusterName}-snapshot-replication`,
            path: args.rolePath,
            permissionsBoundary: args.permissionsBoundary,
            assumeRolePolicy: aws.iam.assumeRolePolicyForPrincipal({
              Service: 's3.amazonaws.com',
            }),
            tags,
          },
          inAccount
        );

  const keyPolicy = aws.iam.getPolicyDocumentOutput(
    {
      statements: [
        args.keyAdministration,
        // Nodes encrypt what they upload; Decrypt is for multipart uploads,
        // which read back their own data keys.
        {
          sid: 'NodesWriteSnapshots',
          effect: 'Allow',
          principals: [{ type: 'AWS', identifiers: args.writerRoleArns }],
          actions: ['kms:GenerateDataKey', 'kms:Decrypt'],
          resources: ['*'],
          conditions: [viaS3],
        },
        // A restore downloads a snapshot through S3 as break-glass.
        {
          sid: 'BreakGlassReadsSnapshots',
          effect: 'Allow',
          principals: [
            { type: 'AWS', identifiers: [`arn:aws:iam::${accountId}:root`] },
          ],
          actions: ['kms:Decrypt'],
          resources: ['*'],
          conditions: [
            viaS3,
            {
              test: 'ArnLike',
              variable: 'aws:PrincipalArn',
              values: [args.breakGlassRolePattern],
            },
          ],
        },
        ...(replicationRole === undefined
          ? []
          : [
              {
                sid: 'ReplicationCopiesSnapshots',
                effect: 'Allow',
                principals: [
                  { type: 'AWS', identifiers: [replicationRole.arn] },
                ],
                actions: ['kms:Decrypt', 'kms:Encrypt', 'kms:GenerateDataKey'],
                resources: ['*'],
                conditions: [viaS3],
              },
            ]),
      ],
    },
    inAccount
  ).json;

  // Multi-Region only with a replica: a key can't become multi-Region later.
  const key = new aws.kms.Key(
    `${name}-snapshot-key`,
    {
      description: `OpenBao Raft snapshots for ${args.stack}`,
      deletionWindowInDays: 30,
      enableKeyRotation: true,
      multiRegion: replicaRegion !== undefined,
      policy: keyPolicy,
      tags,
    },
    // Losing it makes every snapshot unreadable.
    { ...inAccount, ...DURABLE }
  );
  new aws.kms.Alias(
    `${name}-snapshot-key-alias`,
    { name: `alias/${clusterName}-snapshots`, targetKeyId: key.keyId },
    inAccount
  );

  const primary = createBucket({
    resourceName: `${name}-snapshots`,
    bucketName: snapshotBucketName({ clusterName, accountId, region }),
    region: undefined,
    keyArn: key.arn,
    retentionDays,
    breakGlassRolePattern: args.breakGlassRolePattern,
    tags,
    inAccount,
  });
  if (replicaRegion === undefined || replicationRole === undefined) {
    return {
      bucketName: primary.bucket.bucket,
      bucketArn: primary.bucket.arn,
      keyArn: key.arn,
    };
  }

  const replicaKey = new aws.kms.ReplicaKey(
    `${name}-snapshot-key-replica`,
    {
      region: replicaRegion,
      primaryKeyArn: key.arn,
      description: `OpenBao Raft snapshots for ${args.stack} (replica)`,
      deletionWindowInDays: 30,
      policy: keyPolicy,
      tags,
    },
    { ...inAccount, ...DURABLE }
  );
  new aws.kms.Alias(
    `${name}-snapshot-key-replica-alias`,
    {
      region: replicaRegion,
      name: `alias/${clusterName}-snapshots`,
      targetKeyId: replicaKey.keyId,
    },
    inAccount
  );
  const replica = createBucket({
    resourceName: `${name}-snapshots-replica`,
    bucketName: snapshotBucketName({
      clusterName,
      accountId,
      region: replicaRegion,
    }),
    region: replicaRegion,
    keyArn: replicaKey.arn,
    retentionDays,
    breakGlassRolePattern: args.breakGlassRolePattern,
    tags,
    inAccount,
  });

  const replicationPolicy = new aws.iam.RolePolicy(
    `${name}-snapshot-replication`,
    {
      role: replicationRole.id,
      policy: pulumi.jsonStringify({
        Version: '2012-10-17',
        Statement: [
          {
            Sid: 'ReadSourceConfiguration',
            Effect: 'Allow',
            Action: ['s3:GetReplicationConfiguration', 's3:ListBucket'],
            Resource: primary.bucket.arn,
          },
          {
            Sid: 'ReadSourceVersions',
            Effect: 'Allow',
            Action: [
              's3:GetObjectVersionForReplication',
              's3:GetObjectVersionAcl',
              's3:GetObjectVersionTagging',
              's3:GetObjectRetention',
              's3:GetObjectLegalHold',
            ],
            Resource: pulumi.interpolate`${primary.bucket.arn}/*`,
          },
          {
            // No ReplicateDelete: deletions never reach the copy.
            Sid: 'WriteReplica',
            Effect: 'Allow',
            Action: ['s3:ReplicateObject', 's3:ReplicateTags'],
            Resource: pulumi.interpolate`${replica.bucket.arn}/*`,
          },
          {
            Sid: 'DecryptSource',
            Effect: 'Allow',
            Action: 'kms:Decrypt',
            Resource: key.arn,
            Condition: {
              StringEquals: { 'kms:ViaService': `s3.${region}.amazonaws.com` },
            },
          },
          {
            Sid: 'EncryptReplica',
            Effect: 'Allow',
            Action: ['kms:Encrypt', 'kms:GenerateDataKey'],
            Resource: replicaKey.arn,
            Condition: {
              StringEquals: {
                'kms:ViaService': `s3.${replicaRegion}.amazonaws.com`,
              },
            },
          },
        ],
      }),
    },
    inAccount
  );
  new aws.s3.BucketReplicationConfig(
    `${name}-snapshots`,
    {
      bucket: primary.bucket.id,
      role: replicationRole.arn,
      rules: [
        {
          id: 'snapshots',
          status: 'Enabled',
          filter: { prefix: SNAPSHOT_PREFIX },
          deleteMarkerReplication: { status: 'Disabled' },
          sourceSelectionCriteria: {
            sseKmsEncryptedObjects: { status: 'Enabled' },
          },
          destination: {
            bucket: replica.bucket.arn,
            storageClass: 'STANDARD',
            encryptionConfiguration: { replicaKmsKeyId: replicaKey.arn },
          },
        },
      ],
    },
    {
      ...inAccount,
      dependsOn: [primary.versioning, replica.versioning, replicationPolicy],
    }
  );

  return {
    bucketName: primary.bucket.bucket,
    bucketArn: primary.bucket.arn,
    keyArn: key.arn,
  };
}

/**
 * One snapshot bucket: private, versioned, Object-Locked by default for
 * `retentionDays`, encrypted with `keyArn`, and emptied by lifecycle once the
 * lock has run out.
 */
function createBucket(args: {
  resourceName: string;
  bucketName: string;
  /** Unset: the provider's region. */
  region: string | undefined;
  keyArn: pulumi.Input<string>;
  retentionDays: number;
  breakGlassRolePattern: string;
  tags: Record<string, string>;
  inAccount: { provider: aws.Provider; parent: pulumi.Resource };
}) {
  const { resourceName, region, tags, inAccount } = args;
  const inRegion = region === undefined ? {} : { region };
  const bucket = new aws.s3.Bucket(
    resourceName,
    {
      ...inRegion,
      bucket: args.bucketName,
      objectLockEnabled: true,
      forceDestroy: false,
      tags,
    },
    { ...inAccount, ...DURABLE }
  );
  new aws.s3.BucketOwnershipControls(
    resourceName,
    {
      ...inRegion,
      bucket: bucket.id,
      rule: { objectOwnership: 'BucketOwnerEnforced' },
    },
    inAccount
  );
  new aws.s3.BucketPublicAccessBlock(
    resourceName,
    {
      ...inRegion,
      bucket: bucket.id,
      blockPublicAcls: true,
      blockPublicPolicy: true,
      ignorePublicAcls: true,
      restrictPublicBuckets: true,
    },
    inAccount
  );
  // Object Lock turns versioning on; declared so replication can depend on it.
  const versioning = new aws.s3.BucketVersioning(
    resourceName,
    {
      ...inRegion,
      bucket: bucket.id,
      versioningConfiguration: { status: 'Enabled' },
    },
    inAccount
  );
  new aws.s3.BucketServerSideEncryptionConfiguration(
    resourceName,
    {
      ...inRegion,
      bucket: bucket.id,
      rules: [
        {
          applyServerSideEncryptionByDefault: {
            sseAlgorithm: 'aws:kms',
            kmsMasterKeyId: args.keyArn,
          },
          bucketKeyEnabled: true,
        },
      ],
    },
    inAccount
  );
  new aws.s3.BucketObjectLockConfiguration(
    resourceName,
    {
      ...inRegion,
      bucket: bucket.id,
      rule: {
        defaultRetention: {
          mode: SNAPSHOT_LOCK_MODE,
          days: args.retentionDays,
        },
      },
    },
    { ...inAccount, dependsOn: [versioning] }
  );
  // A snapshot expires the day after its lock does; S3 keeps a locked version
  // whatever lifecycle says.
  new aws.s3.BucketLifecycleConfiguration(
    resourceName,
    {
      ...inRegion,
      bucket: bucket.id,
      rules: [
        {
          id: 'expire-snapshots',
          status: 'Enabled',
          filter: { prefix: SNAPSHOT_PREFIX },
          expiration: { days: args.retentionDays + 1 },
          noncurrentVersionExpiration: { noncurrentDays: 1 },
          abortIncompleteMultipartUpload: { daysAfterInitiation: 1 },
        },
      ],
    },
    { ...inAccount, dependsOn: [versioning] }
  );
  new aws.s3.BucketPolicy(
    resourceName,
    {
      ...inRegion,
      bucket: bucket.id,
      policy: pulumi.jsonStringify({
        Version: '2012-10-17',
        Statement: [
          {
            Sid: 'TlsOnly',
            Effect: 'Deny',
            Principal: '*',
            Action: 's3:*',
            Resource: [bucket.arn, pulumi.interpolate`${bucket.arn}/*`],
            Condition: { Bool: { 'aws:SecureTransport': 'false' } },
          },
          {
            // Only break-glass may lift the lock or delete a version early.
            Sid: 'OnlyBreakGlassDeletes',
            Effect: 'Deny',
            Principal: '*',
            Action: [
              's3:BypassGovernanceRetention',
              's3:DeleteObjectVersion',
              's3:PutObjectRetention',
              's3:PutObjectLegalHold',
            ],
            Resource: pulumi.interpolate`${bucket.arn}/*`,
            Condition: {
              ArnNotLike: { 'aws:PrincipalArn': args.breakGlassRolePattern },
            },
          },
        ],
      }),
    },
    inAccount
  );
  return { bucket, versioning };
}
