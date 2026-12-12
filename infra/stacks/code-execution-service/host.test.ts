import { beforeAll, describe, expect, mock, test } from 'bun:test';
import * as pulumi from '@pulumi/pulumi';

const resources: pulumi.runtime.MockResourceArgs[] = [];
const REPOSITORY_ARN =
  'arn:aws:ecr:us-east-1:569036502058:repository/code-execution-service-dev';

beforeAll(async () => {
  pulumi.runtime.setAllConfig({ 'aws:region': 'us-east-1' });
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        return {
          id: `${args.name}-id`,
          state: {
            ...args.inputs,
            arn: `arn:mock:${args.name}`,
            arnSuffix: `suffix/${args.name}`,
            latestVersion: 1,
          },
        };
      },
      call(args) {
        if (args.token === 'aws:index/getCallerIdentity:getCallerIdentity') {
          return { accountId: '569036502058' };
        }
        if (args.token === 'aws:ec2/getVpc:getVpc') {
          return { ...args.inputs, cidrBlock: '10.0.0.0/16' };
        }
        if (args.token === 'aws:ec2/getSecurityGroup:getSecurityGroup') {
          return { ...args.inputs, id: `sg-${args.inputs.name}` };
        }
        if (args.token.startsWith('aws:secretsmanager/')) {
          const name = args.inputs.secretId ?? args.inputs.name;
          return { ...args.inputs, arn: `arn:secret:${name}` };
        }
        return args.inputs;
      },
    },
    'code-execution-service',
    'dev',
    false
  );
  // Avoid the shared barrel's pre-existing ESM cycle and the image build.
  mock.module('../../packages/shared', () => ({
    stack: 'dev',
    CLOUD_TRAIL_SNS_TOPIC_ARN: 'arn:mock:alarms',
  }));
  const { InternalRpcLoadBalancer } = await import(
    '../../packages/resources/src/resources/internal_rpc_load_balancer'
  );
  mock.module('../../packages/resources', () => ({
    ALLOY_IMAGE: 'grafana/alloy@sha256:feed',
    InternalRpcLoadBalancer,
  }));
  mock.module('../../packages/service', () => ({
    EcrImage: class {
      ecr = {
        repository: { arn: pulumi.output(REPOSITORY_ARN) },
        url: pulumi.output('repo-url'),
      };
      image = {
        imageUri: pulumi.output(
          '569036502058.dkr.ecr.us-east-1.amazonaws.com/code-execution-service-dev@sha256:abc'
        ),
      };
    },
  }));
  const { CodeExecutionHosts } = await import('./host');
  new CodeExecutionHosts('code-execution-service', {
    vpcId: 'vpc-1',
    privateSubnetIds: ['subnet-a', 'subnet-b'],
    amiId: 'ami-1',
    instanceType: 'c7i.xlarge',
    desired: 1,
    tags: {},
  });
  await pulumi.runtime.waitForRPCs();
});

function ofType(type: string) {
  return resources.filter((resource) => resource.type === type);
}

function one(type: string) {
  const found = ofType(type);
  expect(found).toHaveLength(1);
  return found[0].inputs;
}

describe('code execution hosts', () => {
  test('require IMDSv2 with a hop limit of one', () => {
    expect(
      one('aws:ec2/launchTemplate:LaunchTemplate').metadataOptions
    ).toEqual({
      httpEndpoint: 'enabled',
      httpTokens: 'required',
      httpPutResponseHopLimit: 1,
      instanceMetadataTags: 'disabled',
    });
  });

  test('pin the image by digest in user data', () => {
    const userData = Buffer.from(
      one('aws:ec2/launchTemplate:LaunchTemplate').userData,
      'base64'
    ).toString();
    expect(userData).toContain(
      'docker pull 569036502058.dkr.ecr.us-east-1.amazonaws.com/code-execution-service-dev@sha256:abc'
    );
  });

  test('register instances behind the RPC NLB, health-checked over HTTP', () => {
    const groups = ofType('aws:lb/targetGroup:TargetGroup');
    expect(groups).toHaveLength(1);
    expect(groups[0].inputs).toMatchObject({
      targetType: 'instance',
      port: 8449,
      healthCheck: { protocol: 'HTTP', port: '8080', path: '/health' },
    });
    const group = one('aws:autoscaling/group:Group');
    expect(group).toMatchObject({
      minSize: 1,
      desiredCapacity: 1,
      maxSize: 2,
      healthCheckType: 'ELB',
      instanceRefresh: {
        strategy: 'Rolling',
        preferences: {
          minHealthyPercentage: 100,
          maxHealthyPercentage: 200,
          autoRollback: true,
        },
      },
    });
    expect(group.targetGroupArns).toEqual(['arn:mock:cx-rpc-dev-targets']);
  });

  test('admit only the agent harness to the RPC port', () => {
    const callerRules = ofType(
      'aws:vpc/securityGroupIngressRule:SecurityGroupIngressRule'
    ).filter((rule) => rule.name.startsWith('cx-rpc-dev-from-'));
    expect(
      callerRules.map((rule) => rule.inputs.referencedSecurityGroupId)
    ).toEqual(['sg-agent-harness-service-sg-dev']);
  });

  test('let hosts out only on HTTPS, HTTP and DNS to the VPC resolver', () => {
    const egress = ofType(
      'aws:vpc/securityGroupEgressRule:SecurityGroupEgressRule'
    )
      .filter((rule) => rule.name.startsWith('code-execution-service-host-'))
      .map(({ inputs }) => [
        inputs.ipProtocol,
        inputs.fromPort,
        inputs.cidrIpv4,
      ]);
    expect(egress).toEqual([
      ['tcp', 443, '0.0.0.0/0'],
      ['tcp', 80, '0.0.0.0/0'],
      ['udp', 53, '10.0.0.0/16'],
      ['tcp', 53, '10.0.0.0/16'],
    ]);
  });

  test('give the host role only image pull, its logs and two secrets', () => {
    const policy = JSON.parse(one('aws:iam/rolePolicy:RolePolicy').policy);
    expect(
      policy.Statement.map(
        (statement: { Action: string[] }) => statement.Action
      )
    ).toEqual([
      ['ecr:GetAuthorizationToken'],
      [
        'ecr:BatchGetImage',
        'ecr:GetDownloadUrlForLayer',
        'ecr:BatchCheckLayerAvailability',
      ],
      ['logs:CreateLogStream', 'logs:PutLogEvents'],
      ['secretsmanager:GetSecretValue'],
    ]);
    expect(policy.Statement[1].Resource).toBe(REPOSITORY_ARN);
    expect(policy.Statement[3].Resource).toEqual([
      'arn:aws:secretsmanager:us-east-1:569036502058:secret:/doppler-sync/code-execution-service/dev/doppler-??????',
      'arn:secret:observability/dev-ingest',
    ]);
    expect(ofType('aws:iam/rolePolicyAttachment:RolePolicyAttachment')).toEqual(
      []
    );
    expect(one('aws:iam/role:Role').managedPolicyArns).toBeUndefined();
  });

  test('return from a deploy only once every host is healthy', () => {
    expect(one('aws:autoscaling/group:Group')).toMatchObject({
      desiredCapacity: 1,
      waitForElbCapacity: 1,
    });
  });

  test('keep a month of logs', () => {
    expect(one('aws:cloudwatch/logGroup:LogGroup')).toMatchObject({
      name: '/macro/code-execution-service/dev',
      retentionInDays: 30,
    });
  });
});
