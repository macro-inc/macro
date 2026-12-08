// The account vault with prod's `Pulumi.prod.yaml` values: the same code as
// dev (`vault.test.ts`), so only what the settings change is checked here.
import { beforeAll, describe, expect, mock, test } from 'bun:test';
import * as pulumi from '@pulumi/pulumi';

const resources: pulumi.runtime.MockResourceArgs[] = [];
const OPENBAO_ACCOUNT = '169344408001';
const DEPLOY_ROLE = `arn:aws:iam::${OPENBAO_ACCOUNT}:role/openbao-deploy/openbao-deploy-prod`;
const REPOSITORY_ARN = `arn:aws:ecr:us-east-1:${OPENBAO_ACCOUNT}:repository/openbao-prod`;

beforeAll(async () => {
  pulumi.runtime.setAllConfig({
    'aws:region': 'us-east-1',
    'openbao:deployRoleArn': DEPLOY_ROLE,
    'openbao:nodeCount': '3',
    'openbao:instanceType': 'm7i.large',
    'openbao:hostname': 'openbao.macro-internal.com',
    'openbao:vpcCidr': '10.90.0.0/16',
    'openbao:replicaRegion': 'us-west-2',
    'openbao:snapshotRetentionDays': '30',
    'openbao:legacyVault': 'false',
  });
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        return {
          id: `${args.name}-id`,
          state: {
            ...args.inputs,
            arn: `arn:mock:${args.name}`,
            keyId: `${args.name}-key-id`,
            latestVersion: 1,
            availabilityZone: args.inputs.availabilityZoneId,
            certPem: `${args.name} PEM`,
            privateKeyPem: 'synthetic key',
            domainValidationOptions: [{}],
            dnsEntries: [
              {
                dnsName: 'vpce-synthetic.amazonaws.com',
                hostedZoneId: 'Z-vpce',
              },
            ],
          },
        };
      },
      call(args) {
        if (args.token === 'aws:index/getCallerIdentity:getCallerIdentity') {
          return { accountId: '569036502058' };
        }
        if (args.token === 'aws:iam/getPolicyDocument:getPolicyDocument') {
          return { json: JSON.stringify(args.inputs.statements) };
        }
        return { ...args.inputs, id: 'pl-s3' };
      },
    },
    'openbao',
    'prod',
    false
  );
  mock.module('../../packages/shared', () => ({
    stack: 'prod',
    CLOUDWATCH_KINESIS_STREAM_ROLE_ARN: 'arn:mock:cloudwatch-kinesis-role',
    DATADOG_KINESIS_FIREHOSE_STREAM_ARN: 'arn:mock:datadog-firehose',
  }));
  mock.module('../../packages/service', () => ({
    EcrImage: class {
      ecr = { repository: { arn: pulumi.output(REPOSITORY_ARN) } };
      image = {
        imageUri: pulumi.output(
          `${OPENBAO_ACCOUNT}.dkr.ecr.us-east-1.amazonaws.com/openbao-prod@sha256:abc`
        ),
      };
    },
  }));
  const { AccountVault } = await import('./vault');
  new AccountVault('openbao-account-vault', {
    region: 'us-east-1',
    documentStorageSecurityGroupId: 'sg-dss',
    sharedVpcId: 'vpc-shared',
    zoneId: 'Z-main',
    publishHostname: true,
  });
  await pulumi.runtime.waitForRPCs();
});

function ofType(type: string) {
  return resources.filter((resource) => resource.type === type);
}

function named(name: string) {
  const match = resources.find((resource) => resource.name === name);
  expect(match).toBeDefined();
  return match as pulumi.runtime.MockResourceArgs;
}

async function resolved<Value>(value: pulumi.Input<Value>): Promise<Value> {
  return new Promise((resolve) => pulumi.output(value).apply(resolve));
}

describe('prod account vault', () => {
  test('runs three nodes, one per zone, on the prod instance type', () => {
    expect(
      ofType('aws:autoscaling/group:Group').map((group) => group.inputs.name)
    ).toEqual(['openbao-prod-0', 'openbao-prod-1', 'openbao-prod-2']);
    expect(
      ofType('aws:ebs/volume:Volume').map(
        (volume) => volume.inputs.availabilityZone
      )
    ).toEqual(['use1-az6', 'use1-az1', 'use1-az2']);
    for (const template of ofType('aws:ec2/launchTemplate:LaunchTemplate')) {
      expect(template.inputs.instanceType).toBe('m7i.large');
    }
    expect(
      ofType('aws:ec2/networkInterface:NetworkInterface').map(
        (networkInterface) => networkInterface.inputs.privateIps
      )
    ).toEqual([['10.90.0.10'], ['10.90.1.11'], ['10.90.2.12']]);
  });

  test('tags and names everything for prod', () => {
    const provider = ofType('pulumi:providers:aws').find((candidate) =>
      candidate.name.startsWith('openbao-account-')
    );
    expect(provider?.name).toBe('openbao-account-prod');
    expect(JSON.parse(provider?.inputs.defaultTags)).toEqual({
      tags: { 'openbao:env': 'prod' },
    });
    for (const group of ofType('aws:autoscaling/group:Group')) {
      expect(group.inputs.tags).toContainEqual({
        key: 'openbao:env',
        value: 'prod',
        propagateAtLaunch: false,
      });
    }
    for (const role of ofType('aws:iam/role:Role')) {
      expect(role.inputs.path).toBe('/openbao/prod/');
      expect(role.inputs.permissionsBoundary).toBe(
        `arn:aws:iam::${OPENBAO_ACCOUNT}:policy/openbao-boundary-prod`
      );
      expect(role.inputs.tags).toMatchObject({ environment: 'prod' });
    }
  });

  test('makes the seal key multi-Region with a us-west-2 replica under the same policy', async () => {
    const sealKey = named('openbao-account-seal-key');
    expect(sealKey.inputs.multiRegion).toBe(true);
    const replica = named('openbao-account-seal-key-replica');
    expect(replica.type).toBe('aws:kms/replicaKey:ReplicaKey');
    expect(replica.inputs).toMatchObject({
      region: 'us-west-2',
      primaryKeyArn: 'arn:mock:openbao-account-seal-key',
    });
    expect(await resolved(replica.inputs.policy as string)).toBe(
      await resolved(sealKey.inputs.policy as string)
    );
    const [administration] = JSON.parse(
      await resolved(sealKey.inputs.policy as string)
    );
    expect(administration.actions).toContain('kms:ReplicateKey');
    expect(administration.conditions[0].values[0]).toBe(DEPLOY_ROLE);
    expect(
      named('openbao-account-seal-key-replica-alias').inputs
    ).toMatchObject({ region: 'us-west-2', name: 'alias/openbao-prod' });
  });

  test('replicates Object-Locked snapshots to us-west-2 under a replica key', () => {
    expect(
      ofType('aws:s3/bucket:Bucket').map((bucket) => [
        bucket.inputs.bucket,
        bucket.inputs.region,
        bucket.inputs.objectLockEnabled,
      ])
    ).toEqual([
      ['openbao-prod-raft-snapshots-169344408001-us-east-1', undefined, true],
      ['openbao-prod-raft-snapshots-169344408001-us-west-2', 'us-west-2', true],
    ]);
    for (const lock of ofType(
      'aws:s3/bucketObjectLockConfiguration:BucketObjectLockConfiguration'
    )) {
      expect(lock.inputs.rule).toEqual({
        defaultRetention: { mode: 'GOVERNANCE', days: 30 },
      });
    }
    expect(named('openbao-account-snapshot-key').inputs.multiRegion).toBe(true);
    expect(named('openbao-account-snapshot-key-replica').inputs).toMatchObject({
      region: 'us-west-2',
      primaryKeyArn: 'arn:mock:openbao-account-snapshot-key',
    });
    const [replication] = ofType(
      'aws:s3/bucketReplicationConfig:BucketReplicationConfig'
    );
    expect(replication.inputs.rules).toEqual([
      {
        id: 'snapshots',
        status: 'Enabled',
        filter: { prefix: 'raft/' },
        deleteMarkerReplication: { status: 'Disabled' },
        sourceSelectionCriteria: {
          sseKmsEncryptedObjects: { status: 'Enabled' },
        },
        destination: {
          bucket: 'arn:mock:openbao-account-snapshots-replica',
          storageClass: 'STANDARD',
          encryptionConfiguration: {
            replicaKmsKeyId: 'arn:mock:openbao-account-snapshot-key-replica',
          },
        },
      },
    ]);
  });

  test('encrypts snapshots with the snapshot key and expires them after the lock', () => {
    const encryption = ofType(
      'aws:s3/bucketServerSideEncryptionConfiguration:BucketServerSideEncryptionConfiguration'
    );
    expect(
      encryption.map(
        (each) => each.inputs.rules[0].applyServerSideEncryptionByDefault
      )
    ).toEqual([
      {
        sseAlgorithm: 'aws:kms',
        kmsMasterKeyId: 'arn:mock:openbao-account-snapshot-key',
      },
      {
        sseAlgorithm: 'aws:kms',
        kmsMasterKeyId: 'arn:mock:openbao-account-snapshot-key-replica',
      },
    ]);
    for (const lifecycle of ofType(
      'aws:s3/bucketLifecycleConfiguration:BucketLifecycleConfiguration'
    )) {
      expect(lifecycle.inputs.rules[0].expiration).toEqual({ days: 31 });
    }
  });

  test('denies lifting the lock to everyone but break-glass', async () => {
    for (const policy of ofType('aws:s3/bucketPolicy:BucketPolicy')) {
      const statements = JSON.parse(
        await resolved(policy.inputs.policy as string)
      ).Statement;
      const onlyBreakGlass = statements.find(
        (statement: { Sid: string }) =>
          statement.Sid === 'OnlyBreakGlassDeletes'
      );
      expect(onlyBreakGlass.Effect).toBe('Deny');
      expect(onlyBreakGlass.Action).toContain('s3:BypassGovernanceRetention');
      expect(onlyBreakGlass.Condition.ArnNotLike['aws:PrincipalArn']).toContain(
        'AWSReservedSSO_OpenBaoBreakGlass_'
      );
    }
  });

  test('points openbao.macro-internal.com at the PrivateLink endpoint', () => {
    const record = named('openbao-account-dns');
    expect(record.inputs).toMatchObject({
      zoneId: 'Z-main',
      name: 'openbao.macro-internal.com',
      type: 'A',
      aliases: [
        {
          name: 'vpce-synthetic.amazonaws.com',
          zoneId: 'Z-vpce',
          evaluateTargetHealth: false,
        },
      ],
    });
    expect(named('openbao-account-certificate').inputs.domainName).toBe(
      'openbao.macro-internal.com'
    );
  });
});
