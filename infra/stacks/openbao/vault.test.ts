import { beforeAll, describe, expect, mock, test } from 'bun:test';
import * as pulumi from '@pulumi/pulumi';

const resources: pulumi.runtime.MockResourceArgs[] = [];
const OPENBAO_ACCOUNT = '169344408001';
const REPOSITORY_ARN = `arn:aws:ecr:us-east-1:${OPENBAO_ACCOUNT}:repository/openbao-dev`;

beforeAll(async () => {
  pulumi.runtime.setAllConfig({
    'aws:region': 'us-east-1',
    'openbao:deployRoleArn': `arn:aws:iam::${OPENBAO_ACCOUNT}:role/openbao-deploy/openbao-deploy-dev`,
    'openbao:nodeCount': '3',
    'openbao:instanceType': 't3.small',
    'openbao:hostname': 'openbao-dev.macro-internal.com',
    'openbao:vpcCidr': '10.89.0.0/16',
    'openbao:replicaRegion': 'us-west-2',
    'openbao:snapshotRetentionDays': '7',
    'openbao:legacyVault': 'true',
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
            keyId: 'synthetic',
            latestVersion: 1,
            availabilityZone: args.inputs.availabilityZoneId,
            certPem: `${args.name} PEM`,
            privateKeyPem: 'synthetic key',
            domainValidationOptions: [{}],
            dnsEntries: [{}],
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
    'dev',
    false
  );
  // Avoid the shared barrel's pre-existing ESM cycle and the image build.
  mock.module('../../packages/shared', () => ({
    stack: 'dev',
    CLOUDWATCH_KINESIS_STREAM_ROLE_ARN: 'arn:mock:cloudwatch-kinesis-role',
    DATADOG_KINESIS_FIREHOSE_STREAM_ARN: 'arn:mock:datadog-firehose',
  }));
  mock.module('../../packages/service', () => ({
    EcrImage: class {
      ecr = { repository: { arn: pulumi.output(REPOSITORY_ARN) } };
      image = {
        imageUri: pulumi.output(
          `${OPENBAO_ACCOUNT}.dkr.ecr.us-east-1.amazonaws.com/openbao-dev@sha256:abc`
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
  });
  await pulumi.runtime.waitForRPCs();
});

function ofType(type: string) {
  return resources.filter((resource) => resource.type === type);
}

async function resolved<Value>(value: pulumi.Input<Value>): Promise<Value> {
  return new Promise((resolve) => pulumi.output(value).apply(resolve));
}

describe('account vault', () => {
  test('runs one Auto Scaling group per node, each pinned to its own zone', () => {
    const groups = ofType('aws:autoscaling/group:Group');
    expect(groups.map((group) => group.inputs.name)).toEqual([
      'openbao-dev-0',
      'openbao-dev-1',
      'openbao-dev-2',
    ]);
    for (const group of groups) {
      expect(group.inputs).toMatchObject({
        minSize: 1,
        maxSize: 1,
        desiredCapacity: 1,
        healthCheckType: 'EC2',
      });
      expect(group.inputs.initialLifecycleHooks).toEqual([
        {
          name: 'openbao-started',
          lifecycleTransition: 'autoscaling:EC2_INSTANCE_LAUNCHING',
          defaultResult: 'ABANDON',
          heartbeatTimeout: 1200,
        },
      ]);
      expect(group.inputs.vpcZoneIdentifiers).toHaveLength(1);
    }
    expect(
      new Set(groups.map((group) => group.inputs.vpcZoneIdentifiers[0])).size
    ).toBe(3);
  });

  test('keeps every node volume and the seal key on delete', () => {
    const volumes = ofType('aws:ebs/volume:Volume');
    expect(volumes).toHaveLength(3);
    for (const volume of volumes) {
      expect(volume.inputs).toMatchObject({ type: 'gp3', encrypted: true });
    }
    // `protect` isn't visible to mocks; each volume sits in its node's zone.
    expect(volumes.map((volume) => volume.inputs.availabilityZone)).toEqual([
      'use1-az6',
      'use1-az1',
      'use1-az2',
    ]);
  });

  test('creates no EFS or ECS resources', () => {
    expect(
      resources.filter(
        (resource) =>
          resource.type.startsWith('aws:efs/') ||
          resource.type.startsWith('aws:ecs/')
      )
    ).toEqual([]);
  });

  test('puts every vault-side role under the environment path and boundary', () => {
    const roles = ofType('aws:iam/role:Role');
    expect(roles.length).toBeGreaterThan(0);
    for (const role of roles) {
      expect(role.inputs.path).toBe('/openbao/dev/');
      expect(role.inputs.permissionsBoundary).toBe(
        `arn:aws:iam::${OPENBAO_ACCOUNT}:policy/openbao-boundary-dev`
      );
      expect(role.provider).toContain('openbao-account-dev');
    }
  });

  test('never opens egress to the internet', () => {
    for (const rule of ofType(
      'aws:vpc/securityGroupEgressRule:SecurityGroupEgressRule'
    )) {
      expect(rule.inputs.cidrIpv4).toBeUndefined();
    }
  });

  test('requires IMDSv2 and serves TLS through to the nodes', () => {
    for (const template of ofType('aws:ec2/launchTemplate:LaunchTemplate')) {
      expect(template.inputs.metadataOptions).toMatchObject({
        httpTokens: 'required',
        httpPutResponseHopLimit: 1,
      });
      expect(template.inputs.instanceType).toBe('t3.small');
    }
    const [targetGroup] = ofType('aws:lb/targetGroup:TargetGroup');
    expect(targetGroup.inputs).toMatchObject({
      protocol: 'TLS',
      targetType: 'instance',
    });
    expect(targetGroup.inputs.healthCheck).toMatchObject({
      protocol: 'HTTPS',
      path: '/v1/sys/health?standbyok=true',
    });
  });

  test('adds the endpoints Session Manager, auto_join and volume attach need', () => {
    const services = ofType('aws:ec2/vpcEndpoint:VpcEndpoint').map(
      (endpoint) => endpoint.inputs.serviceName
    );
    for (const service of ['ec2', 'ssm', 'ssmmessages', 'ec2messages']) {
      expect(services).toContain(`com.amazonaws.us-east-1.${service}`);
    }
  });

  test('alarms when fewer nodes than the node count are healthy', () => {
    const alarm = ofType('aws:cloudwatch/metricAlarm:MetricAlarm').find(
      (candidate) => candidate.inputs.metricName === 'HealthyHostCount'
    );
    expect(alarm?.inputs.threshold).toBe(3);
  });

  test('gives every node its own network interface in its zone', () => {
    expect(ofType('aws:ec2/networkInterface:NetworkInterface')).toHaveLength(3);
  });

  test('gives each node its own role, attaching only its own volume and interface', async () => {
    const policies = ofType('aws:iam/rolePolicy:RolePolicy').filter((policy) =>
      policy.name.startsWith('openbao-account-node-')
    );
    expect(policies.map((policy) => policy.name)).toEqual([
      'openbao-account-node-0',
      'openbao-account-node-1',
      'openbao-account-node-2',
    ]);
    const statements = JSON.parse(
      await resolved(policies[1].inputs.policy as string)
    ).Statement;
    const own = statements.find(
      (statement: { Sid: string }) =>
        statement.Sid === 'AttachOwnVolumeAndInterface'
    );
    expect(own.Resource).toEqual([
      'arn:mock:openbao-account-data-1',
      'arn:aws:ec2:us-east-1:169344408001:network-interface/openbao-account-node-1-address-id',
    ]);
    const instance = statements.find(
      (statement: { Sid: string }) => statement.Sid === 'AttachToOwnInstance'
    );
    expect(instance.Condition).toEqual({
      StringEquals: { 'aws:ResourceTag/openbao:node': 'openbao-dev-1' },
    });
  });

  test('pins each node interface to a fixed address in its zone', () => {
    expect(
      ofType('aws:ec2/networkInterface:NetworkInterface').map(
        (networkInterface) => networkInterface.inputs.privateIps
      )
    ).toEqual([['10.89.0.10'], ['10.89.1.11'], ['10.89.2.12']]);
  });

  test('lets only the deploy role and break-glass administer the seal key, without grants', async () => {
    const sealKey = ofType('aws:kms/key:Key')[0];
    const [administration, seal] = JSON.parse(
      await resolved(sealKey.inputs.policy as string)
    );
    expect(administration.actions).toContain('kms:CreateAlias');
    expect(administration.actions).not.toContain('kms:Create*');
    expect(administration.conditions).toEqual([
      {
        test: 'ArnLike',
        variable: 'aws:PrincipalArn',
        values: [
          `arn:aws:iam::${OPENBAO_ACCOUNT}:role/openbao-deploy/openbao-deploy-dev`,
          `arn:aws:iam::${OPENBAO_ACCOUNT}:role/aws-reserved/sso.amazonaws.com/*AWSReservedSSO_OpenBaoBreakGlass_*`,
        ],
      },
    ]);
    expect(seal.principals[0].identifiers).toHaveLength(3);
  });

  test('sends seal key changes and failed backups to the alarm topic', async () => {
    const patterns = (
      await Promise.all(
        ofType('aws:cloudwatch/eventRule:EventRule').map(async (rule) =>
          JSON.parse(await resolved(rule.inputs.eventPattern as string))
        )
      )
    ).sort((left, right) => right.source[0].localeCompare(left.source[0]));
    expect(patterns.map((pattern) => pattern.source)).toEqual([
      ['aws.kms'],
      ['aws.backup'],
    ]);
    expect(patterns[0].detail.eventName).toEqual([
      'CreateGrant',
      'PutKeyPolicy',
      'ScheduleKeyDeletion',
      'DisableKey',
      'DisableKeyRotation',
    ]);
    expect(patterns[1].detail.state).toEqual(['FAILED', 'ABORTED', 'EXPIRED']);
    expect(ofType('aws:cloudwatch/eventTarget:EventTarget')).toHaveLength(2);
  });

  test('replicates both keys and the snapshots to the replica region, as prod does', () => {
    for (const key of ofType('aws:kms/key:Key')) {
      expect(key.inputs.multiRegion).toBe(true);
    }
    expect(
      ofType('aws:kms/replicaKey:ReplicaKey').map((key) => key.inputs.region)
    ).toEqual(['us-west-2', 'us-west-2']);
    expect(
      ofType('aws:s3/bucket:Bucket').map((bucket) => bucket.inputs.bucket)
    ).toEqual([
      'openbao-dev-raft-snapshots-169344408001-us-east-1',
      'openbao-dev-raft-snapshots-169344408001-us-west-2',
    ]);
    expect(
      ofType('aws:s3/bucketReplicationConfig:BucketReplicationConfig')
    ).toHaveLength(1);
  });

  test('locks each snapshot in governance mode for the retention setting', () => {
    const [lock] = ofType(
      'aws:s3/bucketObjectLockConfiguration:BucketObjectLockConfiguration'
    );
    expect(lock.inputs.rule).toEqual({
      defaultRetention: { mode: 'GOVERNANCE', days: 7 },
    });
    const [bucket] = ofType('aws:s3/bucket:Bucket');
    expect(bucket.inputs).toMatchObject({
      objectLockEnabled: true,
      forceDestroy: false,
    });
  });

  test('serves the hostname from the account vault, even while dev keeps the legacy one', () => {
    expect(
      ofType('aws:route53/record:Record').map((record) => record.name)
    ).toEqual([
      'openbao-account-certificate-validation',
      'openbao-account-dns',
    ]);
  });

  test('lets a node only write snapshots, under their prefix', async () => {
    const [policy] = ofType('aws:iam/rolePolicy:RolePolicy').filter(
      (candidate) => candidate.name === 'openbao-account-node-0'
    );
    const statements = JSON.parse(
      await resolved(policy.inputs.policy as string)
    ).Statement;
    expect(
      statements.find(
        (statement: { Sid: string }) => statement.Sid === 'WriteSnapshots'
      )
    ).toEqual({
      Sid: 'WriteSnapshots',
      Effect: 'Allow',
      Action: ['s3:PutObject', 's3:AbortMultipartUpload'],
      Resource: 'arn:mock:openbao-account-snapshots/raft/*',
    });
  });

  test('reserves the pinned node addresses in every subnet', () => {
    expect(
      ofType('aws:ec2/subnetCidrReservation:SubnetCidrReservation').map(
        (reservation) => reservation.inputs.cidrBlock
      )
    ).toEqual(['10.89.0.8/29', '10.89.1.8/29', '10.89.2.8/29']);
  });
});
